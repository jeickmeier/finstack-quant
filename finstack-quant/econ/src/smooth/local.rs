//! Local polynomial regression and Cleveland's robust LOWESS.
//!
//! Every requested point gets its own weighted fit. Polynomial bandwidth
//! selection refits omitted rows, while LOWESS updates observation weights
//! from residuals before evaluating the final grid.

use super::DensityKernel;
use super::common::{check_xy, finite, invalid, positive};
use finstack_quant_core::{
    Result,
    math::{
        elementary,
        stats::{LeastSquares, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Neighborhood and polynomial selection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LocalMethod {
    /// Kernel-weighted powers of distance from each evaluation point.
    Polynomial {
        /// Highest fitted power, from zero for a local mean through three for a cubic.
        degree: usize,
        /// Compact shape on the unit radius, or a standard Gaussian.
        kernel: DensityKernel,
        /// Positive radii in x units (standard deviations for Gaussian).
        /// Supply several for leave-one-out mean squared error selection.
        bandwidths: Vec<f64>,
    },
    /// Tricube local linear fit with bisquare robustness weights.
    Lowess {
        /// Neighborhood fraction in (0, 1]. Uses floor(span times n) nearest rows, at least four.
        span: f64,
        /// Number of additional reweighting rounds after the initial fit.
        /// Zero retains only distance weights.
        iterations: usize,
    },
}

/// One-dimensional local regression inputs.
///
/// For compact polynomial kernels, bandwidth is the support radius in
/// predictor units. For a Gaussian kernel it is the standard deviation.
/// LOWESS uses a fraction of the training rows instead of a fixed radius.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalSmoothSpec {
    /// One finite predictor per observed response, in the same units as the grid.
    pub x: Vec<f64>,
    /// Nonempty finite responses paired row by row with the predictors.
    pub y: Vec<f64>,
    /// Nonempty prediction points in x units, evaluated independently.
    pub grid: Vec<f64>,
    /// Kernel polynomial or robust nearest-neighbor smoother.
    pub method: LocalMethod,
}

/// Evaluation of a local smoother.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalSmoothFit {
    /// Requested evaluation coordinates in the supplied order, including repeats.
    pub grid: Vec<f64>,
    /// One estimate of the response level at each requested coordinate.
    pub fitted: Vec<f64>,
    /// Count of strictly positive final weights at each grid point.
    pub support: Vec<usize>,
    /// Fixed or selected radius, absent for LOWESS.
    pub bandwidth: Option<f64>,
    /// Leave-one-out mean squared errors in candidate order, empty for fixed fits and LOWESS.
    pub cv_scores: Vec<f64>,
}

struct Neighborhood<'a> {
    spec: &'a LocalSmoothSpec,
    robust: Vec<f64>,
    nearest: usize,
}

impl Neighborhood<'_> {
    fn predict(
        &self,
        point: f64,
        bandwidth: Option<f64>,
        omit: Option<usize>,
    ) -> Result<(f64, usize)> {
        let x = &self.spec.x;
        let (degree, radius, kernel) = match &self.spec.method {
            LocalMethod::Polynomial { degree, kernel, .. } => (
                *degree,
                bandwidth.ok_or_else(|| invalid("missing polynomial bandwidth"))?,
                Some(*kernel),
            ),
            LocalMethod::Lowess { .. } => {
                let mut distances: Vec<_> = x.iter().map(|xi| (xi - point).abs()).collect();
                let radius = *distances
                    .select_nth_unstable_by(self.nearest - 1, f64::total_cmp)
                    .1;
                (1, positive(radius)?, None)
            }
        };
        let mut design = Vec::with_capacity(degree * x.len());
        let mut weights = Vec::with_capacity(x.len());
        let mut outcomes = Vec::with_capacity(x.len());
        for (i, &xi) in x.iter().enumerate() {
            if omit == Some(i) {
                continue;
            }
            let u = finite(xi - point)? / radius;
            let weight = match kernel {
                Some(k) => k.kernel(u)?,
                None if u.abs() < 1. => {
                    self.robust[i] * elementary::powi(1. - elementary::powi(u.abs(), 3), 3)
                }
                None => 0.,
            };
            if weight > 0. {
                weights.push(weight);
                outcomes.push(self.spec.y[i]);
                for power in 1..=degree {
                    design.push(elementary::powi(u, power as i32));
                }
            }
        }
        let n = weights.len();
        if n == 0 {
            return Err(invalid("empty local polynomial neighborhood"));
        }
        let value = if degree == 0 {
            let sum = neumaier_sum(weights.iter().copied())?;
            finite(neumaier_sum(
                weights.iter().zip(outcomes).map(|(w, y)| (w / sum) * y),
            )?)?
        } else {
            LeastSquares::fit(&design, degree, &outcomes, true, Some(&weights))?.coefficients()[0]
        };
        Ok((value, n))
    }

    fn reweight(&mut self, rounds: usize) -> Result<()> {
        let mut residuals = Vec::with_capacity(self.spec.x.len());
        for _ in 0..rounds {
            residuals.clear();
            for (&x, &y) in self.spec.x.iter().zip(&self.spec.y) {
                residuals.push(finite(y - self.predict(x, None, None)?.0)?.abs());
            }
            let scale = median(&residuals)?.ok_or_else(|| invalid("LOWESS has no residuals"))?;
            if scale <= 64. * f64::EPSILON * crate::max_abs(&self.spec.y) {
                break;
            }
            for (weight, &residual) in self.robust.iter_mut().zip(&residuals) {
                let z = (residual / scale / 6.).min(1.);
                *weight = elementary::powi(1. - z * z, 2);
            }
        }
        Ok(())
    }

    fn score(&self, h: f64) -> Result<f64> {
        let mut errors = Vec::with_capacity(self.spec.x.len());
        for (i, (&x, &y)) in self.spec.x.iter().zip(&self.spec.y).enumerate() {
            let estimate = self.predict(x, Some(h), Some(i))?.0;
            errors.push(finite(elementary::powi(estimate - y, 2))?);
        }
        finite(neumaier_sum(errors)? / self.spec.x.len() as f64)
    }
}

/// Fit local polynomials or robust LOWESS, recomputing every requested point.
///
/// # Arguments
///
/// * `spec` - [`crate::LocalSmoothSpec`] pairs finite predictor and response
///   observations with a nonempty prediction grid in predictor units.
///   For degree zero through three choose one positive bandwidth or list
///   candidates for leave-one-out selection. Tied errors favor the first.
///   Alternatively choose LOWESS with at least four observations, a span
///   in (0, 1] and the number of additional robust reweighting rounds.
///
/// # Returns
///
/// A fitted value and positive-weight support count per grid point.
/// Polynomial fits report the chosen bandwidth and, for multiple candidates,
/// the leave-one-out errors. LOWESS chooses a new neighborhood for each
/// point and leaves the common bandwidth absent.
///
/// # Errors
///
/// Rejects unsupported neighborhoods (including any held-out row), deficient
/// weighted designs, invalid parameters, nonfinite data and excessive work.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{DensityKernel, LocalMethod, LocalSmoothSpec, local_smooth};
///
/// let result = local_smooth(&LocalSmoothSpec {
///     x: vec![0., 1., 2., 3., 4., 5.],
///     y: vec![1., 1.7, 3., 2.9, 5.1, 5.8],
///     grid: vec![1.5, 3.5],
///     method: LocalMethod::Polynomial {
///         degree: 1, kernel: DensityKernel::Gaussian, bandwidths: vec![1., 2.],
///     },
/// })?;
/// assert_eq!(result.cv_scores.len(), 2);
/// assert_eq!(result.fitted.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Cleveland (1979), [Robust Locally Weighted Regression and Smoothing Scatterplots](https://doi.org/10.1080/01621459.1979.10481038).
///   The LOWESS branch uses local linear fits and bisquare reweighting.
pub fn local_smooth(spec: &LocalSmoothSpec) -> Result<LocalSmoothFit> {
    check_xy(&spec.x, &spec.y)?;
    if spec.grid.is_empty() {
        return Err(invalid("empty local prediction grid"));
    }
    crate::check_finite(&spec.grid)?;
    let n = spec.x.len();
    let (nearest, passes, candidates) = match &spec.method {
        LocalMethod::Lowess { span, iterations } => {
            if n < 4 || !(*span > 0. && *span <= 1.) {
                return Err(invalid(
                    "LOWESS requires at least four rows and a span in (0,1]",
                ));
            }
            (((span * n as f64).floor() as usize).max(4), *iterations, 0)
        }
        LocalMethod::Polynomial {
            degree, bandwidths, ..
        } => {
            if *degree > 3 || bandwidths.is_empty() {
                return Err(invalid(
                    "local polynomial needs degree 0 to 3 and positive bandwidths",
                ));
            }
            for &h in bandwidths {
                positive(h)?;
            }
            (
                0,
                if bandwidths.len() == 1 {
                    0
                } else {
                    bandwidths.len()
                },
                bandwidths.len(),
            )
        }
    };
    crate::check_workspace(
        n.saturating_mul(60)
            .saturating_add(spec.grid.len().saturating_mul(3))
            .saturating_add(candidates),
    )?;
    crate::check_work(
        n.saturating_mul(spec.grid.len().saturating_add(n.saturating_mul(passes)))
            .saturating_mul(16),
        "local regression",
    )?;
    let mut neighborhood = Neighborhood {
        spec,
        robust: vec![1.; n],
        nearest,
    };
    let mut cv_scores = Vec::new();
    let bandwidth = match &spec.method {
        LocalMethod::Polynomial { bandwidths, .. } => {
            let mut best = bandwidths[0];
            let mut minimum = f64::INFINITY;
            if passes > 0 {
                for &h in bandwidths {
                    let score = neighborhood.score(h)?;
                    cv_scores.push(score);
                    if score < minimum {
                        best = h;
                        minimum = score;
                    }
                }
            }
            Some(best)
        }
        LocalMethod::Lowess { iterations, .. } => {
            neighborhood.reweight(*iterations)?;
            None
        }
    };
    let mut fitted = Vec::with_capacity(spec.grid.len());
    let mut support = Vec::with_capacity(spec.grid.len());
    for &point in &spec.grid {
        let (value, n) = neighborhood.predict(point, bandwidth, None)?;
        fitted.push(value);
        support.push(n);
    }
    Ok(LocalSmoothFit {
        grid: spec.grid.clone(),
        fitted,
        support,
        bandwidth,
        cv_scores,
    })
}
