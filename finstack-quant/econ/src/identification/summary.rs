//! Structural posterior summaries for externally supplied groups of admissible draws.
//!
//! Keep the group axis until computing the lower and upper mean bounds.
//! Pooling first would replace conditional rotation uncertainty with the
//! range across all reduced forms.
use super::estimate::invalid;
use crate::{check_finite, check_level, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::stats::{mean_var, quantile_copy},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Admissible structural rotations of one reduced-form posterior draw.
///
/// The two vectors share a rotation index. Supply a log density in a
/// common parameterization for each complete path, including the Jacobian
/// when changing coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockDraw {
    /// One nonempty finite path per rotation. Use a common width and flatten by
    /// horizon, response and shock, with the shock index varying fastest.
    pub responses: Vec<Vec<f64>>,
    /// One finite joint structural log posterior density per rotation in path order.
    /// Comparable densities determine the modal path and joint envelope.
    pub log_density: Vec<f64>,
}

/// Posterior groups with equal mass per reduced-form draw and equal rotation counts.
///
/// Do not duplicate individual rotations to balance groups. Each row
/// contributes equal posterior mass when ranking paths by density.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockSummarySpec {
    /// Nonempty groups of paths and densities produced under a common structural measure.
    pub draws: Vec<ShockDraw>,
    /// Requested joint credible probability, strictly between zero and one.
    pub level: f64,
}

/// Posterior summaries in the supplied impulse-path coordinate order.
///
/// Use the mode or median target to replay a feasible trajectory.
/// The coordinatewise median and envelope endpoints can combine cells
/// from different rotations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockSummaryFit {
    /// Robust lower mean, averaging the componentwise minimum within each group.
    pub mean_lower: Vec<f64>,
    /// Robust upper mean, averaging the componentwise maximum within each group.
    pub mean_upper: Vec<f64>,
    /// Coordinatewise posterior median. It need not represent a single feasible model.
    pub median: Vec<f64>,
    /// Fry–Pagan admissible draw nearest the median in standardized Euclidean distance.
    pub median_target: Vec<f64>,
    /// Zero-based group and rotation of the median target.
    pub target_index: [usize; 2],
    /// Highest joint structural density path among the supplied draws.
    pub mode: Vec<f64>,
    /// Zero-based group and rotation of the modal path.
    pub mode_index: [usize; 2],
    /// Number of retained highest-density draws to cover the requested mass.
    pub retained: usize,
    /// Coordinatewise minimum among the highest-density joint draws.
    pub hpd_lower: Vec<f64>,
    /// Coordinatewise maximum among the highest-density joint draws.
    pub hpd_upper: Vec<f64>,
}

/// Calculate robust posterior mean bounds, a Fry–Pagan target and Inoue–Kilian joint summary.
///
/// The density must already include the relevant change of variables. Bounds
/// cover the supplied admissible sets. Input order resolves tied distances
/// and densities. No structural posterior is estimated from the paths.
///
/// # Arguments
///
/// * `spec` - [`crate::ShockSummarySpec`] supplies equally weighted posterior
///   groups. For each reduced-form draw include the same positive number
///   of rotations, with one complete finite response vector per rotation.
///   Keep horizon, series and shock coordinates in identical order and units
///   across groups. Match each vector to its finite joint log density under
///   the same measure. Set `level` strictly between zero and one. The joint
///   envelope retains the ceiling of this probability times the path count.
///
/// # Returns
///
/// [`crate::ShockSummaryFit`] contains one entry per input path coordinate
/// in each summary vector. The index pairs refer back to the supplied
/// groups and rotations, including when several paths have equal density.
///
/// # References
///
/// - Fry and Pagan (2011), [Sign Restrictions in Structural Vector Autoregressions: A Critical Review](https://doi.org/10.1257/jel.49.4.938),
///   for choosing an admissible median target.
/// - Inoue and Kilian (2013), [Inference on impulse response functions in structural VAR models](https://doi.org/10.1016/j.jeconom.2013.02.009),
///   for joint density ranking. The envelope here covers the retained finite set.
///
/// # Examples
///
/// Keep two admissible paths for each of two reduced-form draws.
///
/// ```
/// use finstack_quant_econ::{ShockDraw, ShockSummarySpec, summarize_shocks};
///
/// let summary = summarize_shocks(&ShockSummarySpec {
///     draws: vec![
///         ShockDraw { responses: vec![vec![1., 2.], vec![2., 1.]], log_density: vec![0., -1.] },
///         ShockDraw { responses: vec![vec![3., 4.], vec![4., 3.]], log_density: vec![-2., -3.] },
///     ],
///     level: 0.5,
/// })?;
/// assert_eq!(summary.mode_index, [0, 0]);
/// assert_eq!(summary.median_target.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects empty or unbalanced groups, inconsistent paths, nonfinite values,
/// invalid credible mass or excessive work.
pub fn summarize_shocks(spec: &ShockSummarySpec) -> Result<ShockSummaryFit> {
    check_level(spec.level)?;
    let groups = spec.draws.len();
    let rotations = spec.draws.first().map_or(0, |d| d.responses.len());
    let width = spec
        .draws
        .first()
        .and_then(|d| d.responses.first())
        .map_or(0, Vec::len);
    if rotations == 0 || width == 0 {
        return Err(invalid("empty posterior group or impulse path"));
    }
    let n = groups.saturating_mul(rotations);
    check_workspace(n.saturating_mul(8).saturating_add(width.saturating_mul(8)))?;
    check_work(
        n.saturating_mul(width).saturating_mul(8),
        "posterior impulse summary",
    )?;
    let mut paths = Vec::with_capacity(n);
    let mut mean_lower = vec![0.; width];
    let mut mean_upper = vec![0.; width];
    for d in &spec.draws {
        if d.responses.len() != rotations
            || d.log_density.len() != rotations
            || d.responses.iter().any(|p| p.len() != width)
        {
            return Err(invalid(
                "unaligned posterior group, impulse path or density",
            ));
        }
        check_finite(d.log_density.iter().chain(d.responses.iter().flatten()))?;
        paths.extend(d.responses.iter().zip(&d.log_density));
        for j in 0..width {
            let values = d.responses.iter().map(|p| p[j]);
            mean_lower[j] += values.clone().fold(f64::INFINITY, f64::min) / groups as f64;
            mean_upper[j] += values.fold(f64::NEG_INFINITY, f64::max) / groups as f64;
        }
    }
    let mut median = Vec::with_capacity(width);
    let mut distances = vec![0.; n];
    for j in 0..width {
        let sample: Vec<_> = paths.iter().map(|(p, _)| p[j]).collect();
        let target =
            quantile_copy(&sample, 0.5)?.ok_or_else(|| invalid("empty response sample"))?;
        median.push(target);
        if let Some(variance) = mean_var(&sample)?.1.filter(|v| *v > 0.) {
            for (distance, x) in distances.iter_mut().zip(sample) {
                let z = (x - target) / variance.sqrt();
                *distance += z * z;
            }
        }
    }
    check_finite(distances.iter().chain(&mean_lower).chain(&mean_upper))?;
    let mut order: Vec<_> = (0..n).collect();
    let target = *order
        .iter()
        .min_by(|&&i, &&j| distances[i].total_cmp(&distances[j]))
        .ok_or_else(|| invalid("no posterior draws"))?;
    order.sort_by(|&i, &j| paths[j].1.total_cmp(paths[i].1));
    let mode = order[0];
    let retained = (spec.level * n as f64).ceil() as usize;
    let mut hpd_lower = paths[mode].0.clone();
    let mut hpd_upper = hpd_lower.clone();
    for &i in &order[..retained] {
        for (j, &v) in paths[i].0.iter().enumerate() {
            hpd_lower[j] = hpd_lower[j].min(v);
            hpd_upper[j] = hpd_upper[j].max(v);
        }
    }
    let pair = |i: usize| [i / rotations, i % rotations];
    Ok(ShockSummaryFit {
        mean_lower,
        mean_upper,
        median,
        median_target: paths[target].0.clone(),
        target_index: pair(target),
        mode: paths[mode].0.clone(),
        mode_index: pair(mode),
        retained,
        hpd_lower,
        hpd_upper,
    })
}
