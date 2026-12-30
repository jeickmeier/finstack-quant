//! Multiway cluster intersections and Conley spatial HAC on fitted influence rows.
use crate::{
    CovarianceInput, CovarianceOutput, CustomCovarianceSpec, check_work, check_workspace,
    custom_covariance, regression::covariance::component,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{asin, cos, hypot, sin},
        linalg::{covariance_from_correlation, symmetric_eigen},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Least squares with multiway clustered or spatial covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SandwichSpec {
    /// Ordinary or weighted design, with grouping labels for multiway clustering only.
    pub regression: CustomCovarianceSpec,
    /// Spatial rule. Omit to cluster on all supplied grouping dimensions.
    pub conley: Option<Conley>,
    /// Apply CR1 separately to each cluster intersection. Unavailable for spatial HAC.
    #[serde(default)]
    pub adjust: bool,
    /// Clip negative eigenvalues to zero before inference. Otherwise reject indefinite estimates.
    #[serde(default)]
    pub project: bool,
}

/// Distance metric for spatial covariance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DistanceMetric {
    /// Planar coordinates in the units of the cutoff.
    Euclidean,
    /// Latitude and longitude in degrees, spherical distance in kilometres.
    Haversine,
}

/// Spatial and optional time taper. Self pairs always receive unit weight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Conley {
    /// One location per observation, in regression order.
    pub coordinates: Vec<[f64; 2]>,
    /// Distance convention and coordinate units.
    pub metric: DistanceMetric,
    /// Finite positive radius. Use kilometres with latitude and longitude.
    pub cutoff: f64,
    /// Linear taper to zero at the cutoff. False uses an inclusive rectangular window.
    pub bartlett: bool,
    /// Integer observation periods. Omit both time fields for purely spatial dependence.
    pub periods: Option<Vec<i32>>,
    /// Maximum lag L, with time weight 1 - lag/(L+1) inside the window.
    pub max_lag: Option<u32>,
}

/// Estimates, spatial or clustered uncertainty and audit information.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SandwichFit {
    /// Coefficient order on both covariance axes.
    pub names: Vec<String>,
    /// Least-squares estimates in original units.
    pub coefficients: Vec<f64>,
    /// Covariance after any requested projection.
    pub covariance: Vec<Vec<f64>>,
    /// Standard errors in coefficient units.
    pub std_errors: Vec<f64>,
    /// Intersection counts in ascending nonzero subset mask order, dimension zero in the low bit.
    pub clusters: Vec<usize>,
    /// Number of strictly negative eigenvalues replaced by zero.
    pub clipped: usize,
}

fn overflow() -> Error {
    Error::Computation("sandwich accumulation failed".into())
}

fn multiway(c: &CovarianceInput, adjust: bool, counts: &mut Vec<usize>) -> Result<Vec<Vec<f64>>> {
    let (d, n, k) = (c.groups.len(), c.n_obs, c.rank);
    if d == 0 || d >= usize::BITS as usize {
        return Err(Error::Validation(
            "expected a supported number of cluster dimensions".into(),
        ));
    }
    let subsets = (1usize << d) - 1;
    check_work(
        subsets.saturating_mul(n).saturating_mul(d + k * k),
        "cluster intersections",
    )?;
    check_workspace(n.saturating_mul(6 * k + 2 * d + 8).saturating_add(subsets))?;
    let transpose = |rows: &[Vec<f64>]| {
        (0..k)
            .flat_map(|a| rows.iter().map(move |row| row[a]))
            .collect::<Vec<_>>()
    };
    let scores = transpose(&c.scores);
    let bounds = transpose(&c.score_bounds);
    let correction = adjust.then_some((n - 1) as f64 / c.residual_df as f64);
    let mut sums = vec![NeumaierAccumulator::new(); k * k];
    for mask in 1..=subsets {
        let labels = (0..n).map(|i| {
            (0..d)
                .filter(|j| mask & (1 << j) != 0)
                .map(|j| c.groups[j][i].as_str())
                .collect::<Vec<_>>()
        });
        let part = component(&scores, &bounds, labels, correction)?;
        counts.push(part.count);
        let sign = if mask.count_ones() % 2 == 1 { 1. } else { -1. };
        for (sum, value) in sums.iter_mut().zip(part.matrix.into_iter().flatten()) {
            sum.add(sign * value).map_err(|_| overflow())?;
        }
    }
    sums.chunks_exact(k)
        .map(|row| {
            row.iter()
                .map(|sum| sum.get_total().map_err(|_| overflow()))
                .collect()
        })
        .collect()
}

impl Conley {
    fn weight(&self, i: usize, j: usize) -> f64 {
        let time = match (&self.periods, self.max_lag) {
            (Some(periods), Some(lags)) => {
                (1. - f64::from(periods[i].abs_diff(periods[j])) / (f64::from(lags) + 1.)).max(0.)
            }
            _ => 1.,
        };
        let [a, b] = self.coordinates[i];
        let [x, y] = self.coordinates[j];
        let dist = match self.metric {
            DistanceMetric::Euclidean => hypot(a - x, b - y),
            DistanceMetric::Haversine => {
                let hav = |degrees: f64| {
                    let s = sin(degrees.to_radians() * 0.5);
                    s * s
                };
                let h = hav(a - x) + cos(a.to_radians()) * cos(x.to_radians()) * hav(b - y);
                2. * 6371.0088 * asin(h.min(1.).sqrt())
            }
        };
        if dist > self.cutoff {
            0.
        } else if self.bartlett {
            time * (1. - dist / self.cutoff)
        } else {
            time
        }
    }

    fn estimate(&self, c: &CovarianceInput) -> Result<Vec<Vec<f64>>> {
        let (n, k) = (c.n_obs, c.rank);
        if !c.groups.is_empty()
            || !self.cutoff.is_finite()
            || self.cutoff <= 0.
            || self.coordinates.len() != n
            || self.periods.as_ref().map(Vec::len) != self.max_lag.map(|_| n)
            || self.coordinates.iter().any(|&[a, b]| {
                !a.is_finite()
                    || !b.is_finite()
                    || (self.metric == DistanceMetric::Haversine
                        && (a.abs() > 90. || b.abs() > 180.))
            })
        {
            return Err(Error::Validation("Conley requires one valid location per row, positive radius, paired time fields and no clusters".into()));
        }
        check_work(n.saturating_mul(n).saturating_mul(k), "spatial covariance")?;
        let mut sums = vec![NeumaierAccumulator::new(); k * k];
        for (i, row) in c.scores.iter().enumerate() {
            let mut local = vec![NeumaierAccumulator::new(); k];
            for (j, other) in c.scores.iter().enumerate() {
                let w = self.weight(i, j);
                for (sum, score) in local.iter_mut().zip(other) {
                    sum.add(w * score).map_err(|_| overflow())?;
                }
            }
            for (a, score) in row.iter().enumerate() {
                for b in 0..=a {
                    sums[a * k + b]
                        .add(score * local[b].get_total().map_err(|_| overflow())?)
                        .map_err(|_| overflow())?;
                }
            }
        }
        (0..k)
            .map(|a| {
                (0..k)
                    .map(|b| {
                        sums[a.max(b) * k + a.min(b)]
                            .get_total()
                            .map_err(|_| overflow())
                    })
                    .collect()
            })
            .collect()
    }
}

fn project(matrix: &mut [Vec<f64>]) -> Result<usize> {
    let k = matrix.len();
    check_work(k.saturating_pow(3), "covariance projection")?;
    let (e, v) = symmetric_eigen(&matrix.iter().flatten().copied().collect::<Vec<_>>(), k)
        .map_err(|_| Error::Computation("covariance eigendecomposition failed".into()))?;
    let clipped = e.iter().filter(|&&x| x < 0.).count();
    if clipped > 0 {
        for a in 0..k {
            for b in (0..=a).rev() {
                let value =
                    neumaier_sum((0..k).map(|j| v[a * k + j] * e[j].max(0.) * v[b * k + j]))
                        .map_err(|_| overflow())?;
                // A rank-one projection can round outward by one ulp at
                // perfect correlation. Round within the exact bound of
                // the two stored variances, computed before this entry.
                let value = if a == b {
                    value
                } else {
                    let bound = covariance_from_correlation(1., matrix[a][a], matrix[b][b])?;
                    value.clamp(-bound, bound)
                };
                matrix[a][b] = value;
                matrix[b][a] = value;
            }
        }
    }
    Ok(clipped)
}

/// Compute multiway cluster or spatial HAC covariance for least squares.
///
/// # Arguments
///
/// * `spec` - Complete regression rows, cluster dimensions or spatial kernel,
///   correction and projection policy. A group ID is local to its dimension.
pub fn sandwich(spec: &SandwichSpec) -> Result<SandwichFit> {
    let mut clusters = Vec::new();
    let mut clipped = 0;
    let fit = custom_covariance(&spec.regression, |context| {
        let mut matrix = match &spec.conley {
            None => multiway(context, spec.adjust, &mut clusters)?,
            Some(_) if spec.adjust => {
                return Err(Error::Validation("CR1 requires cluster groups".into()));
            }
            Some(rule) => rule.estimate(context)?,
        };
        if spec.project {
            clipped = project(&mut matrix)?;
        }
        Ok(CovarianceOutput {
            names: context.names.clone(),
            matrix,
        })
    })?;
    Ok(SandwichFit {
        names: fit.estimate.names,
        coefficients: fit.coefficients,
        covariance: fit.estimate.matrix,
        std_errors: fit.std_errors,
        clusters,
        clipped,
    })
}
