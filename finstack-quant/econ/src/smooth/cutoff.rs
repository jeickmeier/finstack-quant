//! Local polynomial cutoff designs and an independent empirical CDF density screen.
//!
//! Assign ties to the right in both designs. The effect estimate uses a
//! separate polynomial pilot to correct bias. The density screen recomputes
//! the empirical distribution in every fixed-width jackknife sample.

use super::common::{check_xy, finite, invalid, positive};
use crate::{RdFit, RdSpec, causal::rd::polynomial_rd};
use finstack_quant_core::{
    Result,
    math::{
        elementary,
        special_functions::norm_cdf,
        stats::{LeastSquares, mean},
        summation::{neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Compact kernels for local cutoff regressions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CutoffKernel {
    /// Linearly declining weights, excluding the bandwidth endpoints.
    Triangular,
    /// Equal weight through both bandwidth endpoints and zero outside.
    Uniform,
    /// Quadratically declining weights, excluding the bandwidth endpoints.
    Epanechnikov,
}

impl CutoffKernel {
    pub(crate) fn weight(self, delta: f64, h: f64) -> f64 {
        let distance = delta.abs();
        match self {
            Self::Uniform if distance <= h => 1.,
            Self::Triangular if distance < h => (h - distance) / h,
            Self::Epanechnikov if distance < h => ((h - distance) / h) * (1. + distance / h),
            _ => 0.,
        }
    }
}

/// Local polynomial treatment-effect design.
///
/// The main regression estimates a jump at the cutoff. The higher-degree
/// pilot estimates its leading bias. Both windows need enough distinct
/// scores on each side to identify their polynomials.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscontinuitySpec {
    /// Finite assignment scores in observation order.
    pub score: Vec<f64>,
    /// Finite outcomes aligned row by row with the supplied assignment scores.
    pub y: Vec<f64>,
    /// One finite treatment receipt per score for a fuzzy design. The effect
    /// is measured per unit of treatment. Omit to estimate a sharp outcome jump.
    pub treatment: Option<Vec<f64>>,
    /// Finite assignment threshold. Ties enter the right side.
    pub cutoff: f64,
    /// Local degree, one or two. The bias pilot uses one additional power.
    pub degree: usize,
    /// Kernel used in both the estimation and pilot windows.
    pub kernel: CutoffKernel,
    /// Positive estimation half-width in score units. Omit for plug-in selection.
    pub bandwidth: Option<f64>,
    /// Positive pilot half-width in score units. Omit for plug-in selection.
    pub bias_bandwidth: Option<f64>,
    /// Two-sided normal interval coverage strictly between zero and one.
    pub level: f64,
}

/// Local design settings and effect estimates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscontinuityFit {
    /// Polynomial degree for the main estimate, one less than the bias pilot.
    pub degree: usize,
    /// Weight profile shared by the two sides and both polynomial windows.
    pub kernel: CutoffKernel,
    /// Jump, bias correction, normal intervals, actual widths and effective rows.
    pub fit: RdFit,
    /// True when the main width was selected by plug-in MSE.
    pub automatic_bandwidth: bool,
    /// True when the pilot width was selected by plug-in MSE.
    pub automatic_bias_bandwidth: bool,
}

/// Running-variable density diagnostic, independent of any treatment or outcome.
///
/// Choose the same score units for the cutoff and bandwidth. Support must
/// remain sufficient for both local fits after removing any one observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DensityJumpSpec {
    /// One finite assignment score per observation, with repeated values allowed.
    pub score: Vec<f64>,
    /// Finite cutoff in score units, including ties on the right.
    pub cutoff: f64,
    /// Positive half-width in score units, fixed across jackknife replications.
    pub bandwidth: f64,
    /// One-sided empirical CDF polynomial degree, one or two.
    pub degree: usize,
    /// Weight profile shared by the left and right local CDF fits.
    pub kernel: CutoffKernel,
}

/// One-sided CDF derivatives, without truncating negative estimates.
///
/// The jackknife holds the bandwidth fixed. Its uncertainty excludes any
/// selection of that width. Each deletion must leave full-rank designs on
/// both sides with positive residual degrees of freedom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DensityJumpFit {
    /// Estimated CDF slope just below the cutoff, per score unit.
    pub left: f64,
    /// Estimated CDF slope on the side including the cutoff, per score unit.
    pub right: f64,
    /// Right minus left density per score unit.
    pub jump: f64,
    /// Delete-one jackknife standard error per score unit.
    pub std_error: f64,
    /// Two-sided normal tail probability, absent for zero jackknife variation.
    pub p_value: Option<f64>,
}

fn validate(score: &[f64], cutoff: f64, degree: usize) -> Result<()> {
    if score.is_empty() || !cutoff.is_finite() || !(1..=2).contains(&degree) {
        return Err(invalid(
            "cutoff design requires observations, finite cutoff and degree 1 or 2",
        ));
    }
    crate::check_finite(score)?;
    crate::check_workspace(score.len().saturating_mul(96))
}

// Within a side x always denotes score minus cutoff, scaled in common
// units so the pilot and candidate moment powers are directly comparable.
#[derive(Default)]
struct Sample {
    x: Vec<f64>,
    y: Vec<f64>,
    weights: Vec<f64>,
}

impl Sample {
    fn push(&mut self, x: f64, y: f64, w: f64) {
        self.x.push(x);
        self.y.push(y);
        self.weights.push(w);
    }

    fn supported(&self, d: usize) -> bool {
        if self.x.len() <= d + 1 {
            return false;
        }
        let mut distinct = Vec::with_capacity(d + 1);
        for &x in &self.x {
            if !distinct.contains(&x) {
                distinct.push(x);
                if distinct.len() > d {
                    return true;
                }
            }
        }
        false
    }

    fn fit(&self, d: usize) -> Result<LeastSquares> {
        if !self.supported(d) {
            return Err(invalid(
                "insufficient distinct scores or rows in local polynomial window",
            ));
        }
        let mut design = Vec::with_capacity(d * self.x.len());
        for &x in &self.x {
            for power in 1..=d {
                design.push(elementary::powi(x, power as i32));
            }
        }
        LeastSquares::fit(&design, d, &self.y, true, Some(&self.weights))
    }
}

struct Pilot {
    sample: Sample,
    beta: Vec<f64>,
    variance: f64,
}

impl Pilot {
    fn fit(sample: Sample, d: usize) -> Result<Self> {
        let model = sample.fit(d)?;
        let variance = finite(
            neumaier_sum(model.residuals().iter().map(|r| r * r))?
                / (sample.x.len() - d - 1) as f64,
        )?;
        Ok(Self {
            sample,
            beta: model.coefficients().to_vec(),
            variance,
        })
    }

    // Exact fixed-design coefficient weights capture boundary asymmetry.
    // Plug in the first omitted power for bias and a side-specific residual
    // variance for the variance of this coefficient.
    fn mse(&self, h: f64, kernel: CutoffKernel, d: usize, target: usize) -> Result<Option<f64>> {
        let mut local = Sample::default();
        for (&x, &y) in self.sample.x.iter().zip(&self.sample.y) {
            let w = kernel.weight(x, h);
            if w > 0. {
                local.push(x, y, w);
            }
        }
        if !local.supported(d) {
            return Ok(None);
        }
        let n = local.x.len();
        let model = local.fit(d)?;
        let map = model.coefficient_weights()?;
        let weights = &map[target * n..(target + 1) * n];
        let omitted = neumaier_sum(
            weights
                .iter()
                .zip(&local.x)
                .map(|(a, x)| a * elementary::powi(*x, d as i32 + 1)),
        )?;
        let variance = self.variance * neumaier_sum(weights.iter().map(|a| a * a))?;
        Ok(Some(finite(
            elementary::powi(self.beta[d + 1] * omitted, 2) + variance,
        )?))
    }
}

const WINDOWS: usize = 64;

fn select(
    pilots: &[Pilot; 2],
    scale: f64,
    kernel: CutoffKernel,
    d: usize,
    target: usize,
) -> Result<f64> {
    let mut minimum = f64::INFINITY;
    let mut width = None;
    for i in 1..=WINDOWS {
        let h = i as f64 / (WINDOWS - 1) as f64;
        let mut mse = 0.;
        for pilot in pilots {
            let Some(loss) = pilot.mse(h, kernel, d, target)? else {
                mse = f64::INFINITY;
                break;
            };
            mse += loss;
        }
        if mse < minimum {
            minimum = mse;
            width = Some(h);
        }
    }
    positive(scale * width.ok_or_else(|| invalid("no supported plug-in bandwidth"))?)
}

fn widths(spec: &DiscontinuitySpec) -> Result<(f64, f64)> {
    for &h in [spec.bandwidth, spec.bias_bandwidth].iter().flatten() {
        positive(h)?;
    }
    if let (Some(h), Some(b)) = (spec.bandwidth, spec.bias_bandwidth) {
        return Ok((h, b));
    }
    crate::check_work(
        spec.score.len().saturating_mul(WINDOWS * 2 * 25),
        "cutoff bandwidth pilots",
    )?;
    let scale = positive(
        spec.score
            .iter()
            .map(|x| (x - spec.cutoff).abs())
            .fold(0., f64::max),
    )?;
    let mut samples = [Sample::default(), Sample::default()];
    let mut receipts = [Vec::new(), Vec::new()];
    for (i, &x) in spec.score.iter().enumerate() {
        let side = usize::from(x >= spec.cutoff);
        samples[side].push((x - spec.cutoff) / scale, spec.y[i], 1.);
        if let Some(t) = &spec.treatment {
            receipts[side].push(t[i]);
        }
    }
    let degree = spec.degree + 1 + usize::from(spec.bias_bandwidth.is_none());
    if spec.treatment.is_some() {
        let mut outcome = [0.; 2];
        let mut treatment = [0.; 2];
        for (i, side) in samples.iter().enumerate() {
            let model = side.fit(degree)?;
            outcome[i] = model.coefficients()[0];
            let weights = model.coefficient_weight_column(0)?;
            treatment[i] = scaled_dot(&weights, &receipts[i])?;
        }
        let first = treatment[1] - treatment[0];
        if first.abs() <= 64. * f64::EPSILON * crate::max_abs(&treatment) {
            return Err(invalid("unidentified fuzzy treatment pilot"));
        }
        let ratio = finite((outcome[1] - outcome[0]) / first)?;
        for (sample, d) in samples.iter_mut().zip(receipts) {
            for (y, t) in sample.y.iter_mut().zip(d) {
                *y = finite((-ratio).mul_add(t, *y))?;
            }
        }
    }
    let [left, right] = samples;
    let pilots = [Pilot::fit(left, degree)?, Pilot::fit(right, degree)?];
    let h = match spec.bandwidth {
        Some(h) => h,
        None => select(&pilots, scale, spec.kernel, spec.degree, 0)?,
    };
    let b = match spec.bias_bandwidth {
        Some(b) => b,
        None => select(
            &pilots,
            scale,
            spec.kernel,
            spec.degree + 1,
            spec.degree + 1,
        )?,
    };
    Ok((h, b))
}

/// Estimate a sharp or fuzzy local polynomial discontinuity with HC0 inference.
///
/// Missing half-widths minimize summed one-sided plug-in MSE on 64 radii,
/// from 1/63 to 64/63 of the largest observed cutoff distance. Global
/// side-specific regressions estimate variance and the first omitted powers.
/// The estimation window targets intercepts, the pilot its highest coefficient.
/// Fuzzy bandwidths use the residualized outcome at the global jump ratio.
/// Interpreting effects requires continuity, plus exclusion and monotone
/// take-up for a fuzzy local treatment effect.
///
/// # Arguments
///
/// * `spec` - [`crate::DiscontinuitySpec`] pairs each finite assignment score
///   with an outcome and, for a fuzzy design, a treatment receipt.
///   The cutoff uses score units and ties go to the right. Choose local
///   degree one or two, a common kernel and interval coverage in (0, 1).
///   Set positive estimation and pilot half-widths in score units or
///   omit either width for automatic selection.
///
/// # Returns
///
/// A [`crate::RdFit`] with the right-minus-left outcome jump, effective
/// support and both conventional and bias-corrected intervals. In a fuzzy
/// design the estimate divides by the treatment jump. Inspect `weak_treatment`
/// and the two selection flags before interpreting the estimate.
///
/// # Errors
///
/// Rejects malformed inputs, excessive work, numerically unidentified
/// treatment jumps or insufficient support for any required polynomial.
///
/// # Examples
///
/// Estimate a sharp design with fixed main and pilot windows.
///
/// ```
/// use finstack_quant_econ::{CutoffKernel, DiscontinuitySpec, discontinuity};
///
/// let estimate = discontinuity(&DiscontinuitySpec {
///     score: vec![
///         -4.5, -4., -3.5, -2.9, -2., -1.5, -1., -0.3, 0., 0.2, 0.8,
///         1.4, 1.9, 2.8, 3.5, 4., 4.5,
///     ],
///     y: vec![
///         -3., -2.2, -1.9, -0.2, -1.2, 0.6, 0.2, 1.4, 4., 4.3, 3.9,
///         5.8, 5., 7.3, 7., 8.9, 9.,
///     ],
///     treatment: None, cutoff: 0., degree: 1, kernel: CutoffKernel::Triangular,
///     bandwidth: Some(3.5), bias_bandwidth: Some(4.5), level: 0.95,
/// })?;
/// assert!(!estimate.automatic_bandwidth);
/// assert!(estimate.fit.treatment_jump.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Calonico, Cattaneo and Titiunik (2014), [Robust Nonparametric Confidence Intervals for Regression-Discontinuity Designs](https://doi.org/10.3982/ECTA11757).
///   The correction uses a higher-degree pilot. This implementation uses HC0 inference.
pub fn discontinuity(spec: &DiscontinuitySpec) -> Result<DiscontinuityFit> {
    validate(&spec.score, spec.cutoff, spec.degree)?;
    crate::check_level(spec.level)?;
    check_xy(&spec.score, &spec.y)?;
    if let Some(treatment) = &spec.treatment {
        check_xy(&spec.score, treatment)?;
    }
    let (bandwidth, bias_bandwidth) = widths(spec)?;
    let rd_spec = RdSpec {
        cutoff: spec.cutoff,
        bandwidth,
        bias_bandwidth,
        level: spec.level,
    };
    let fit = polynomial_rd(
        &spec.score,
        &spec.y,
        spec.treatment.as_deref(),
        &rd_spec,
        spec.degree,
        spec.kernel,
    )?;
    Ok(DiscontinuityFit {
        degree: spec.degree,
        kernel: spec.kernel,
        fit,
        automatic_bandwidth: spec.bandwidth.is_none(),
        automatic_bias_bandwidth: spec.bias_bandwidth.is_none(),
    })
}

fn slopes(scores: &[f64], spec: &DensityJumpSpec, omit: Option<usize>) -> Result<[f64; 2]> {
    let n = (scores.len() - usize::from(omit.is_some())) as f64;
    let mut samples = [Sample::default(), Sample::default()];
    let mut end = 0;
    for (i, &x) in scores.iter().enumerate() {
        if omit == Some(i) {
            continue;
        }
        let delta = finite(x - spec.cutoff)?;
        let weight = spec.kernel.weight(delta, spec.bandwidth);
        if weight > 0. {
            while end < scores.len() && scores[end] <= x {
                end += 1;
            }
            let rank = end - usize::from(omit.is_some_and(|j| j < end));
            samples[usize::from(x >= spec.cutoff)].push(delta, rank as f64 / n, weight);
        }
    }
    let mut result = [0.; 2];
    for (v, mut side) in result.iter_mut().zip(samples) {
        // Scale by the actual support, so a wide uniform window cannot
        // underflow the quadratic column on a tightly clustered sample.
        let scale = crate::max_abs(&side.x);
        if scale <= 0. {
            return Err(invalid(
                "insufficient score variation for the density screen",
            ));
        }
        for x in &mut side.x {
            *x /= scale;
        }
        *v = finite(side.fit(spec.degree)?.coefficients()[1] / scale)?;
    }
    Ok(result)
}

/// Screen for sorting at a cutoff using one-sided empirical CDF derivatives.
/// Recompute the right-continuous empirical CDF and both local fits after each
/// deletion. A density jump alone cannot establish assignment manipulation.
///
/// # Arguments
///
/// * `spec` - [`crate::DensityJumpSpec`] supplies the full set of finite
///   assignment scores, the cutoff and a fixed positive half-width
///   in score units. Choose degree one or two and a common kernel for
///   both sides. Retain scores outside the window because they enter
///   the empirical CDF. Observations at the cutoff belong to the right.
///
/// # Returns
///
/// Left and right density estimates, their right-minus-left difference and
/// a delete-one standard error, all in inverse score units. Zero jackknife
/// variation leaves the two-sided probability absent.
///
/// # Errors
///
/// Rejects nonfinite scores, unsupported leave-one-out fits, invalid settings,
/// excessive work or nonfinite estimates.
///
/// # Examples
///
/// Check a running variable independently of outcomes and treatment status.
///
/// ```
/// use finstack_quant_econ::{CutoffKernel, DensityJumpSpec, density_jump};
///
/// let fit = density_jump(&DensityJumpSpec {
///     score: vec![-4., -3., -2., -1., 0., 0.5, 2., 3., 4.],
///     cutoff: 0.0, bandwidth: 5.0, degree: 1, kernel: CutoffKernel::Uniform,
/// })?;
/// assert!(fit.std_error.is_finite());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Cattaneo, Jansson and Ma (2020), [Simple Local Polynomial Density Estimators](https://doi.org/10.1080/01621459.2019.1635480).
///   This screen uses fixed windows and a delete-one jackknife for uncertainty.
pub fn density_jump(spec: &DensityJumpSpec) -> Result<DensityJumpFit> {
    validate(&spec.score, spec.cutoff, spec.degree)?;
    positive(spec.bandwidth)?;
    let n = spec.score.len();
    crate::check_work(n.saturating_pow(2).saturating_mul(9), "density jackknife")?;
    let mut scores = spec.score.clone();
    scores.sort_by(f64::total_cmp);
    let [left, right] = slopes(&scores, spec, None)?;
    let jump = finite(right - left)?;
    let mut draws = Vec::with_capacity(n);
    for i in 0..n {
        let [l, r] = slopes(&scores, spec, Some(i))?;
        draws.push(finite(r - l)?);
    }
    let average = mean(&draws)?.ok_or_else(|| invalid("empty density jackknife"))?;
    let variance = neumaier_sum(draws.iter().map(|d| elementary::powi(d - average, 2)))?
        * ((n - 1) as f64 / n as f64);
    let std_error = finite(variance.sqrt())?;
    let p_value = if std_error > 0. {
        Some(2. * norm_cdf(-finite(jump.abs() / std_error)?)?)
    } else {
        None
    };
    Ok(DensityJumpFit {
        left,
        right,
        jump,
        std_error,
        p_value,
    })
}
