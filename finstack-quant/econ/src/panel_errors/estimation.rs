//! Estimate pooled or within slopes and account for dependence across
//! entities.
//!
//! A feasible AR correction changes the pooled estimating equation before
//! covariance estimation. Driscoll–Kraay aggregates influences by actual date.
//! Pairwise and casewise corrections differ in which dates contribute to
//! residual moments while retaining all fitted rows in the sandwich.

use crate::{HacKernel, PanelIndex, PanelSummary, panel, series::correlogram};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::validate_covariance_matrix,
        stats::LeastSquares,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Contemporaneous or serial covariance for a panel estimator.
///
/// Driscoll–Kraay needs at least two distinct retained dates. Pairwise
/// estimation needs two shared dates per pair. Casewise estimation needs
/// at least two dates on which all retained entities appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelCovariance {
    /// Unscaled HAC of date sums of coefficient influences.
    DriscollKraay {
        /// Integer lag bandwidth b below the distinct retained date count.
        /// Zero uses contemporaneous date sums alone. Positive b sets scale b
        /// + 1.
        bandwidth: usize,
        /// Quadratic spectral includes all pairs at positive bandwidth. Other windows stop at b.
        kernel: HacKernel,
    },
    /// Estimate each residual second moment on its pair's common dates.
    Pairwise,
    /// Estimate every residual second moment on dates observed for all units.
    Casewise,
}

/// Optional single feasible Prais–Winsten transformation of a pooled equation.
///
/// Each estimated AR coefficient requires nonzero variation in lagged
/// residuals on adjacent dates and must have absolute value below one. A
/// calendar gap restarts the stationary scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelAr {
    /// Leave the equation unwhitened, as required for within estimation.
    None,
    /// Pool lag products over all units for one AR coefficient.
    Common,
    /// Estimate one AR coefficient per unit.
    Individual,
}

/// Finite panel data and choices for slope and covariance estimation.
///
/// With `within` enabled, set `intercept` to false and `ar` to `None`.
/// Otherwise set `panel.time_effects` to false. At least two entities must
/// remain after any singleton pruning.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelErrorsSpec {
    /// Finite predictors as a flat `y.len() × names.len()` row-major matrix,
    /// excluding the constant. Supply at least one column if `intercept` is
    /// false.
    pub x: Vec<f64>,
    /// One finite outcome per predictor row in consistent response units.
    pub y: Vec<f64>,
    /// Nonblank slope labels in predictor order, unique after trimming and
    /// excluding `intercept`.
    pub names: Vec<String>,
    /// Unique unit and date keys. Time effects require within estimation.
    pub panel: PanelIndex,
    /// Include a leading constant in the pooled equation.
    pub intercept: bool,
    /// Absorb entity and optionally time effects instead of pooling.
    pub within: bool,
    /// Residual AR correction, available for pooled estimation only.
    pub ar: PanelAr,
    /// Dependence model for inference after any transformation.
    pub covariance: PanelCovariance,
}

/// Estimates and exact sample support for the panel covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelErrorsFit {
    /// Coefficient and covariance axis labels, including a leading constant if fitted.
    pub names: Vec<String>,
    /// Estimated coefficients in response units per predictor unit.
    pub coefficients: Vec<f64>,
    /// Square sampling covariance in `names` order, without degrees-of-freedom scaling.
    pub covariance: Vec<Vec<f64>>,
    /// Square roots of the diagonal covariance entries.
    pub std_errors: Vec<f64>,
    /// Final transformed residuals in retained row order.
    pub residuals: Vec<f64>,
    /// Zero-based retained input indices in original order, aligned with residuals.
    pub rows: Vec<usize>,
    /// Rank, projection convergence and exclusions for within fits, absent for pooled fits.
    pub absorption: Option<PanelSummary>,
    /// Sorted unit codes for pair counts, AR estimates and overlap axes.
    pub entities: Vec<i32>,
    /// Consecutive observation pairs per retained entity.
    pub pair_counts: Vec<usize>,
    /// Estimated lag coefficient per entity, repeated if common and empty if unused.
    pub rho: Vec<f64>,
    /// Counts of exact date pairs at lags zero through the reported bandwidth only, otherwise empty.
    pub lag_counts: Vec<usize>,
    /// Shared date counts by entity pair in `entities` order on both axes, empty for HAC.
    pub overlap: Vec<Vec<usize>>,
}

pub(super) struct Sample {
    pub(super) entities: Vec<i32>,
    pub(super) groups: Vec<Vec<usize>>,
    pub(super) periods: Vec<i32>,
}

impl Sample {
    pub(super) fn new(index: &PanelIndex, rows: &[usize]) -> Result<Self> {
        let codes: Vec<_> = rows.iter().map(|&i| index.entities[i]).collect();
        let periods: Vec<_> = rows.iter().map(|&i| index.periods[i]).collect();
        let order = panel::sorted_rows(&codes, &periods)?;
        let groups: Vec<_> = order
            .chunk_by(|&a, &b| codes[a] == codes[b])
            .map(<[usize]>::to_vec)
            .collect();
        if groups.len() < 2 {
            return Err(Error::Validation(
                "Panel estimation requires at least two entities".into(),
            ));
        }
        let entities = groups.iter().map(|g| codes[g[0]]).collect();
        Ok(Self {
            entities,
            groups,
            periods,
        })
    }

    pub(super) fn consecutive(&self, a: usize, b: usize) -> bool {
        self.periods[a].checked_add(1) == Some(self.periods[b])
    }

    pub(super) fn pairs<'a>(
        &'a self,
        group: &'a [usize],
    ) -> impl Iterator<Item = (usize, usize)> + 'a {
        group
            .windows(2)
            .filter(|w| self.consecutive(w[0], w[1]))
            .map(|w| (w[0], w[1]))
    }

    pub(super) fn pair_counts(&self) -> Vec<usize> {
        self.groups.iter().map(|g| self.pairs(g).count()).collect()
    }
}

pub(super) fn columns(
    x: &[f64],
    y: &[f64],
    index: &PanelIndex,
    names: &[String],
    intercept: bool,
) -> Result<Vec<Vec<f64>>> {
    let n = y.len();
    let k = names.len() + usize::from(intercept);
    if k == 0
        || n <= k
        || n.checked_mul(names.len()) != Some(x.len())
        || index.periods.len() != n
        || index.entities.len() != n
    {
        return Err(Error::Validation("Panel predictors, outcome and keys must align with positive residual degrees of freedom".into()));
    }
    crate::check_names(names, true)?;
    crate::check_finite(x.iter().chain(y))?;
    crate::check_workspace(n.saturating_mul(k.saturating_mul(8).saturating_add(32)))?;
    let mut data = vec![y.to_vec()];
    if intercept {
        data.push(vec![1.; n]);
    }
    data.extend(panel::columns_of(x, names.len()));
    Ok(data)
}

/// Estimate pooled or within slopes and panel-robust standard errors.
///
/// For Prais–Winsten, regress pooled OLS residuals on their exact one-period
/// lags without a constant. Restart each contiguous run at stationary scale.
/// Panel-corrected errors use uncentered residual moments with divisor equal
/// to the reported overlap and every retained row in the sandwich.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelErrorsSpec`] aligns each finite outcome with one
///   flat row-major predictor row and a unique entity–period key. Supply levels
///   without an intercept column. For within estimation disable both the
///   explicit intercept and AR correction. For pooled estimation disable time
///   effects. Select the dependence model according to the available date
///   overlap and retain at least two entities.
///
/// # Returns
///
/// Coefficients with sampling covariance, transformed residuals and input row
/// indices. For Driscoll–Kraay inspect `lag_counts` for exact date spacing.
/// For the panel corrections inspect `overlap` for the number of dates behind
/// each moment.
///
/// # Errors
///
/// Rejects inconsistent keys, unidentified designs, unsupported lag estimates,
/// nonstationary AR estimates, insufficient date support for the selected
/// covariance or an indefinite covariance matrix.
///
/// # References
///
/// - Driscoll and Kraay (1998). [Consistent Covariance Matrix Estimation with
///   Spatially Dependent Panel Data](https://doi.org/10.1162/003465398557825).
///   The HAC option uses date sums of coefficient influences.
/// - Beck and Katz (1995). [What To Do (and Not to Do) with Time-Series
///   Cross-Section Data](https://doi.org/10.2307/2082979). The panel-corrected
///   options expose pairwise and complete-date overlap separately.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{PanelAr, PanelCovariance, PanelErrorsSpec, PanelIndex, panel_errors};
///
/// let fit = panel_errors(&PanelErrorsSpec {
///     names: vec!["sales".into()],
///     x: vec![1., 2., 4., 3., 4., 1.],
///     y: vec![2., 3., 3., 2., 5., 1.],
///     panel: PanelIndex {
///         entities: vec![1, 1, 1, 2, 2, 2],
///         periods: vec![1, 2, 3, 1, 2, 4],
///         time_effects: false,
///     },
///     intercept: true, within: false, ar: PanelAr::None,
///     covariance: PanelCovariance::Casewise,
/// })?;
/// assert_eq!(fit.overlap[0][1], 2);
/// assert_eq!(fit.rows, [0, 1, 2, 3, 4, 5]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn panel_errors(spec: &PanelErrorsSpec) -> Result<PanelErrorsFit> {
    if (spec.within && (spec.intercept || spec.ar != PanelAr::None))
        || (!spec.within && spec.panel.time_effects)
    {
        return Err(Error::Validation("Within estimation absorbs the intercept and excludes AR correction. Time effects require within estimation".into()));
    }
    let mut data = columns(&spec.x, &spec.y, &spec.panel, &spec.names, spec.intercept)?;
    let absorption = spec
        .within
        .then(|| panel::absorb(&mut data, &spec.panel))
        .transpose()?;
    let rows = absorption
        .as_ref()
        .map_or_else(|| (0..spec.y.len()).collect(), |p| p.rows.clone());
    let sample = Sample::new(&spec.panel, &rows)?;
    let k = data.len() - 1;
    if rows.len() <= k + absorption.as_ref().map_or(0, |p| p.absorbed_rank) {
        return Err(Error::Validation(
            "No residual degrees of freedom after absorption".into(),
        ));
    }
    let solve = |data: &[Vec<f64>]| {
        LeastSquares::fit(&panel::row_major(&data[1..]), k, &data[0], false, None)
            .map_err(|err| crate::map_core_numeric("Panel regression failed", err))
    };
    let mut fit = solve(&data)?;
    let mut rho = Vec::new();
    if spec.ar != PanelAr::None {
        rho = whiten(&sample, &mut data, fit.residuals(), spec.ar)?;
        fit = solve(&data)?;
    }
    let b = fit.coefficient_weights()?;
    let errors = fit.residuals();
    let mut dates = Calendar::new();
    for (g, group) in sample.groups.iter().enumerate() {
        for &i in group {
            dates
                .entry(i64::from(sample.periods[i]))
                .or_default()
                .push((g, i));
        }
    }
    let mut lag_counts = vec![];
    let mut overlap = vec![];
    let covariance = match spec.covariance {
        PanelCovariance::DriscollKraay { bandwidth, kernel } => {
            if dates.len() < 2 || bandwidth >= dates.len() {
                return Err(Error::Validation(
                    "Driscoll–Kraay needs multiple dates and bandwidth below the date count".into(),
                ));
            }
            let times = dates.keys().copied().collect::<Vec<_>>();
            let mut scores = vec![vec![]; k];
            for pairs in dates.values() {
                for (j, score) in scores.iter_mut().enumerate() {
                    score.push(neumaier_sum(
                        pairs
                            .iter()
                            .map(|&(_, i)| b[j * rows.len() + i] * errors[i]),
                    )?);
                }
            }
            let slices = scores.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let covariance = correlogram::long_run_sum(&times, &slices, bandwidth, kernel, false)?;
            lag_counts = correlogram::lag_counts(&times, bandwidth + 1);
            covariance
        }
        method => {
            let (matrix, counts) = pcse(&dates, sample.groups.len(), errors, &b, method)?;
            overlap = counts;
            matrix
        }
    };
    validate_covariance_matrix(&panel::row_major(&covariance), k)?;
    let std_errors = covariance
        .iter()
        .enumerate()
        .map(|(j, row)| crate::ensure_finite_computation(row[j].sqrt(), "Invalid panel variance"))
        .collect::<Result<_>>()?;
    Ok(PanelErrorsFit {
        names: crate::with_intercept_name(&spec.names, spec.intercept),
        coefficients: fit.coefficients().to_vec(),
        covariance,
        std_errors,
        residuals: errors.to_vec(),
        rows,
        absorption,
        pair_counts: sample.pair_counts(),
        entities: sample.entities,
        rho,
        lag_counts,
        overlap,
    })
}

fn whiten(
    sample: &Sample,
    data: &mut [Vec<f64>],
    errors: &[f64],
    method: PanelAr,
) -> Result<Vec<f64>> {
    let tolerance = crate::regression::linear::residual_tolerance(&data[0], false);
    let estimate = |groups: &[Vec<usize>]| -> Result<f64> {
        let pairs = || groups.iter().flat_map(|g| sample.pairs(g));
        let scale = pairs().map(|(a, _)| errors[a].abs()).fold(0., f64::max);
        if scale <= tolerance {
            return Err(Error::Validation(
                "Prais–Winsten requires identified lagged residual variation".into(),
            ));
        }
        let denominator = neumaier_sum(pairs().map(|(a, _)| {
            let lag = errors[a] / scale;
            lag * lag
        }))?;
        let numerator =
            neumaier_sum(pairs().map(|(a, b)| (errors[a] / scale) * (errors[b] / scale)))?;
        if numerator.abs() >= denominator {
            return Err(Error::Validation("Prais–Winsten needs supported lags with nonzero variation and stationary AR coefficients".into()));
        }
        Ok(numerator / denominator)
    };
    let rho = if method == PanelAr::Common {
        vec![estimate(&sample.groups)?; sample.groups.len()]
    } else {
        sample
            .groups
            .iter()
            .map(|g| estimate(std::slice::from_ref(g)))
            .collect::<Result<Vec<_>>>()?
    };
    for (group, &r) in sample.groups.iter().zip(&rho) {
        let scale = ((1. - r) * (1. + r)).sqrt();
        for column in data.iter_mut() {
            // Reverse iteration leaves every lag in original units.
            for (j, &i) in group.iter().enumerate().rev() {
                column[i] = if j > 0 && sample.consecutive(group[j - 1], i) {
                    (-r).mul_add(column[group[j - 1]], column[i])
                } else {
                    scale * column[i]
                };
            }
        }
    }
    Ok(rho)
}

type Calendar = BTreeMap<i64, Vec<(usize, usize)>>;
type Pcse = (Vec<Vec<f64>>, Vec<Vec<usize>>);

fn pcse(
    dates: &Calendar,
    units: usize,
    errors: &[f64],
    b: &[f64],
    method: PanelCovariance,
) -> Result<Pcse> {
    let n = errors.len();
    let k = b.len() / n;
    crate::check_workspace(
        units
            .saturating_mul(units)
            .saturating_mul(4)
            .saturating_add(k.saturating_mul(k).saturating_mul(4)),
    )?;
    crate::check_work(
        n.saturating_mul(units.saturating_add(k))
            .saturating_mul(k + 1),
        "Panel-corrected covariance",
    )?;
    let mut counts = vec![vec![0usize; units]; units];
    let mut moments = vec![vec![NeumaierAccumulator::new(); units]; units];
    for group in dates.values() {
        if method == PanelCovariance::Casewise && group.len() != units {
            continue;
        }
        for &(g, i) in group {
            for &(h, j) in group {
                counts[g][h] += 1;
                moments[g][h].add(errors[i] * errors[j])?;
            }
        }
    }
    let mut sigma = vec![vec![0.; units]; units];
    for (g, row) in counts.iter().enumerate() {
        for (h, &count) in row.iter().enumerate() {
            if count < 2 {
                return Err(Error::Validation("Panel-corrected covariance requires at least two overlapping dates for every entity pair".into()));
            }
            sigma[g][h] = moments[g][h].get_total()? / count as f64;
        }
    }
    // Multiply the block-diagonal covariance by one weight vector at
    // a time. No N-by-N matrix, even for long, sparse panels.
    let mut matrix = vec![vec![0.; k]; k];
    let mut weighted = vec![0.; n];
    for a in 0..k {
        for group in dates.values() {
            for &(g, i) in group {
                weighted[i] = neumaier_sum(group.iter().map(|&(h, j)| sigma[g][h] * b[a * n + j]))?;
            }
        }
        for c in a..k {
            matrix[a][c] =
                neumaier_sum(weighted.iter().enumerate().map(|(i, w)| w * b[c * n + i]))?;
            matrix[c][a] = matrix[a][c];
        }
    }
    Ok((matrix, counts))
}
