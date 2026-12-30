//! Local polynomial regression and Cleveland's robust LOWESS.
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
    /// Weighted regression on centered powers.
    Polynomial {
        /// Degree from zero through three.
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
        iterations: usize,
    },
}

/// One-dimensional local regression inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalSmoothSpec {
    /// Nonempty finite predictor values.
    pub x: Vec<f64>,
    /// Finite responses in predictor order.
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
    /// Unmodified predictor grid.
    pub grid: Vec<f64>,
    /// Response-scale estimates in grid order.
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
/// * `spec` - Aligned predictor and response rows, prediction grid and smoothing
///   method. Ties in leave-one-out error select the first candidate.
///
/// # Errors
///
/// Rejects unsupported neighborhoods (including any held-out row), deficient
/// weighted designs, invalid parameters, nonfinite data and excessive work.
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
