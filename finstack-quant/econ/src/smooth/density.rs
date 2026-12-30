//! Unit-variance kernels. See Sheather and Jones (1991) for direct plug-in bandwidths.
//!
//! The density and CDF use the same scaled kernel. Compact kernels require a
//! shape-specific conversion from component standard deviation to support
//! radius. Local polynomial regression takes the radius directly.

use super::common::{finite, invalid, positive};
use finstack_quant_core::{
    Result,
    math::{
        elementary,
        special_functions::{norm_cdf, norm_pdf},
        stats::{quantile_sorted, std_dev},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Shape of a nonnegative kernel for density or local regression.
///
/// For density estimation, the compact support radii are √5, √6 and √3
/// times the bandwidth for Epanechnikov, triangular and uniform shapes.
/// For local regression, compact kernels use the bandwidth itself as radius.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DensityKernel {
    /// Normal density, supported on the entire real line.
    Gaussian,
    /// Concave quadratic taper with bounded support.
    Epanechnikov,
    /// Weight decreases linearly from the center to zero at either boundary.
    Triangular,
    /// Equal weight on the closed support interval and zero outside.
    Uniform,
}

impl DensityKernel {
    // Compact regression kernels use a support radius. Densities below
    // divide the argument and the height by the unit-variance radius.
    pub(super) fn kernel(self, z: f64) -> Result<f64> {
        let u = z.abs();
        if !u.is_finite() {
            return Ok(0.);
        }
        Ok(match self {
            Self::Gaussian => norm_pdf(z)?,
            Self::Epanechnikov if u < 1. => 0.75 * (1. - u * u),
            Self::Triangular if u < 1. => 1. - u,
            Self::Uniform if u <= 1. => 0.5,
            _ => 0.,
        })
    }
    fn cumulative(self, z: f64) -> Result<f64> {
        // Evaluate the smaller tail directly, avoiding cancellation at -1.
        let t = (1. - z.abs()).max(0.);
        let tail = match self {
            Self::Gaussian => return norm_cdf(z),
            Self::Epanechnikov => 0.25 * t * t * (3. - t),
            Self::Triangular => 0.5 * t * t,
            Self::Uniform => 0.5 * t,
        };
        Ok(if z < 0. { tail } else { 1. - tail })
    }
    fn radius(self) -> f64 {
        match self {
            Self::Gaussian => 1.,
            Self::Epanechnikov => 5f64.sqrt(),
            Self::Triangular => 6f64.sqrt(),
            Self::Uniform => 3f64.sqrt(),
        }
    }
    fn energy(self) -> f64 {
        (match self {
            Self::Gaussian => 0.5 / PI.sqrt(),
            Self::Epanechnikov => 0.6,
            Self::Triangular => 2. / 3.,
            Self::Uniform => 0.5,
        }) / self.radius()
    }
}

/// Bandwidth rule for kernel densities.
///
/// Automatic methods start from the smaller of sample standard deviation
/// and interquartile range divided by 1.34, falling back to the standard
/// deviation if the interquartile range vanishes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DensityBandwidth {
    /// Positive kernel standard deviation in observation units.
    Fixed(f64),
    /// 0.9 times robust sample scale times sample size to the power −1/5.
    Silverman,
    /// Two-stage direct plug-in with Gaussian derivative pilots and exact pair sums.
    SheatherJones,
}

/// Univariate density evaluation on caller-selected points.
///
/// Each observation centers one kernel. The grid is independent of the
/// sample and may contain repeated points. A fixed bandwidth allows even
/// a single observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DensitySpec {
    /// Finite observations with equal mass, including any repeated values.
    pub x: Vec<f64>,
    /// Nonempty finite evaluation points in observation units.
    pub grid: Vec<f64>,
    /// Unit-variance kernel shape before scaling by the bandwidth.
    pub kernel: DensityKernel,
    /// Fixed bandwidth or automatic selection for a nonconstant sample.
    pub bandwidth: DensityBandwidth,
}

/// Kernel density and actual bandwidth on the original scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DensityFit {
    /// Original evaluation points in input order.
    pub grid: Vec<f64>,
    /// Density per unit of the predictor at each grid point.
    pub density: Vec<f64>,
    /// Cumulative probability through each point, integrating the same kernel mixture.
    pub cdf: Vec<f64>,
    /// Standard deviation of each component kernel in predictor units.
    pub bandwidth: f64,
    /// Kernel shape used in the mixture.
    pub kernel: DensityKernel,
    /// Total number of equally weighted observations, counting duplicates.
    pub n_obs: usize,
}

// Evaluate the Gaussian derivative functionals in robust-scale units.
// Hermite polynomial parity makes upper and lower triangles identical.
fn derivative(x: &[f64], scale: f64, h: f64, order: i32) -> Result<f64> {
    let mut rows = Vec::with_capacity(x.len());
    for (i, &xi) in x.iter().enumerate() {
        let values = x[..=i].iter().enumerate().map(|(j, xj)| {
            let u = ((xi - xj) / scale) / h;
            if u.abs() > 40. {
                return 0.;
            }
            let t = u * u;
            let factor = if order == 6 {
                ((t - 15.) * t + 45.) * t - 15.
            } else {
                (t - 6.) * t + 3.
            };
            let mult = if i == j { 1. } else { 2. };
            mult * factor * elementary::exp(-t / 2.)
        });
        rows.push(neumaier_sum(values)?);
    }
    finite(
        neumaier_sum(rows)?
            / (elementary::powi(x.len() as f64, 2)
                * (2. * PI).sqrt()
                * elementary::powi(h, order + 1)),
    )
}

fn bandwidth(spec: &DensitySpec) -> Result<f64> {
    if let DensityBandwidth::Fixed(h) = spec.bandwidth {
        return positive(h);
    }
    let mut ordered = spec.x.clone();
    ordered.sort_by(f64::total_cmp);
    let sd = std_dev(&ordered)?
        .ok_or_else(|| invalid("automatic bandwidth needs multiple observations"))?;
    let q = |p| quantile_sorted(&ordered, p)?.ok_or_else(|| invalid("empty sample"));
    let iqr = (q(0.75)? - q(0.25)?) / 1.34;
    let scale = positive(if iqr > 0. { sd.min(iqr) } else { sd })?;
    let n = ordered.len() as f64;
    if spec.bandwidth == DensityBandwidth::Silverman {
        return positive(0.9 * scale * elementary::pow(n, -0.2));
    }
    crate::check_work(
        ordered.len().saturating_pow(2).saturating_mul(2),
        "density derivative pilots",
    )?;
    let psi8 = 105. / (32. * PI.sqrt());
    let g6 = elementary::pow(30. / ((2. * PI).sqrt() * psi8 * n), 1. / 9.);
    let psi6 = derivative(&ordered, scale, g6, 6)?;
    let g4 = positive(elementary::pow(
        -6. / ((2. * PI).sqrt() * psi6 * n),
        1. / 7.,
    ))?;
    let psi4 = derivative(&ordered, scale, g4, 4)?;
    positive(scale * elementary::pow(spec.kernel.energy() / (n * psi4), 0.2))
}

/// Evaluate a kernel mixture with bandwidth measured as a standard deviation.
///
/// # Arguments
///
/// * `spec` - [`crate::DensitySpec`] supplies a nonempty, equally weighted finite
///   sample and finite evaluation points in the same units. Repeated
///   observations each contribute mass. Choose a kernel and either a
///   positive component standard deviation in observation units or an
///   automatic rule. Automatic selection needs a nonconstant sample.
///   The grid may be unsorted and extend beyond the observed range.
///
/// # Returns
///
/// Density per observation unit and cumulative probability at each supplied
/// grid point in input order. The actual bandwidth is the standard deviation
/// of one mixture component. Cumulative probabilities integrate the kernel
/// directly and do not depend on grid spacing.
///
/// # Errors
///
/// Rejects empty or nonfinite samples or grids, nonpositive bandwidths,
/// constant automatic samples, excessive work and unresolved derivative pilots.
///
/// # Examples
///
/// Evaluate a return distribution at three thresholds in decimal return units.
///
/// ```
/// use finstack_quant_econ::{DensityBandwidth, DensityKernel, DensitySpec, density};
///
/// let fit = density(&DensitySpec {
///     x: vec![-0.02, -0.01, 0.0, 0.01, 0.03],
///     grid: vec![-0.01, 0.0, 0.01],
///     kernel: DensityKernel::Gaussian,
///     bandwidth: DensityBandwidth::Fixed(0.005),
/// })?;
/// assert_eq!(fit.cdf.len(), 3);
/// assert_eq!(fit.bandwidth, 0.005);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Sheather and Jones (1991), [A Reliable Data-Based Bandwidth Selection Method for Kernel Density Estimation](https://doi.org/10.1111/j.2517-6161.1991.tb01857.x).
///   The automatic `SheatherJones` choice uses the two-stage direct plug-in variant.
pub fn density(spec: &DensitySpec) -> Result<DensityFit> {
    let n = spec.x.len();
    if n == 0 || spec.grid.is_empty() {
        return Err(invalid(
            "density requires observations and evaluation points",
        ));
    }
    crate::check_finite(&spec.x)?;
    crate::check_finite(&spec.grid)?;
    crate::check_workspace(n.saturating_add(spec.grid.len()).saturating_mul(3))?;
    crate::check_work(
        n.saturating_mul(spec.grid.len()).saturating_mul(2),
        "kernel density",
    )?;
    let h = bandwidth(spec)?;
    let width = positive(spec.kernel.radius() * h)?;
    let mut density = Vec::with_capacity(spec.grid.len());
    let mut cdf = Vec::with_capacity(spec.grid.len());
    let mut terms = Vec::with_capacity(n);
    let mut probabilities = Vec::with_capacity(n);
    for &point in &spec.grid {
        terms.clear();
        probabilities.clear();
        for &x in &spec.x {
            let z = finite(point - x)? / width;
            terms.push(spec.kernel.kernel(z)?);
            probabilities.push(spec.kernel.cumulative(z)?);
        }
        cdf.push(finite(
            neumaier_sum(probabilities.iter().copied())? / n as f64,
        )?);
        density.push(finite(
            neumaier_sum(terms.iter().copied())? / n as f64 / width,
        )?);
    }
    Ok(DensityFit {
        grid: spec.grid.clone(),
        density,
        cdf,
        bandwidth: h,
        kernel: spec.kernel,
        n_obs: n,
    })
}
