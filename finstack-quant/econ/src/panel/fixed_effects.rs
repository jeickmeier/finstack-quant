//! Common panel sample, fixed-effect absorption and within regression.
//!
//! The retained entity–period graph determines the effect rank. All columns
//! share its pruning mask, so the same input indices label transformed rows
//! and downstream residual diagnostics.

use crate::regression::linear;
use crate::{Covariance, LinearFit, LinearSpec};
use finstack_quant_core::{Error, Result, math::stats::mean};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Keep numerical projection noise below the design rank threshold. Stopping
// at 1e-12 can make two columns differing only by date effects look distinct.
const TOLERANCE: f64 = 8.0 * f64::EPSILON;
const MAX_ITERATIONS: usize = 10_000;
// At most two graph nodes per input row. Allow for both adjacency lists,
// the period map, edge and row permutations, peeling/DFS buffers and scratch.
const GRAPH_ELEMENTS_PER_ROW: usize = 32;

/// Aligned unit and date codes for an unweighted panel.
///
/// Supply keys in observation order. Absorption groups identical codes even
/// if their rows are interleaved. No rows are inserted for missing dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelIndex {
    /// Entity codes, one per input row. Codes may be nonconsecutive.
    pub entities: Vec<i32>,
    /// Ordered integer periods in the original row order. Gaps are allowed,
    /// and each entity-period pair must be unique.
    pub periods: Vec<i32>,
    /// Absorb date effects as well as entity effects when true.
    pub time_effects: bool,
}

/// Regression specification for entity or entity-plus-date effects.
///
/// The panel determines which effects to remove. The covariance choice
/// independently determines which retained keys define clusters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeSpec {
    /// One nonblank slope label per predictor, unique after trimming. Reserve
    /// `intercept` because the effects absorb the constant.
    pub names: Vec<String>,
    /// One entity and date per outcome. Enable `time_effects` to absorb date
    /// indicators alongside entity intercepts.
    pub panel: PanelIndex,
    /// Classical inference or CR0 or CR1 clustering by entity alone or jointly
    /// by entity and period. Clusters are formed after pruning.
    pub covariance: Covariance,
    /// Coverage probability of each coefficient interval, strictly between zero and one.
    pub level: f64,
}

/// Sample and convergence information for the common within transformation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelSummary {
    /// Retained zero-based input indices in original order.
    pub rows: Vec<usize>,
    /// Zero-based input indices removed by recursive singleton pruning, in input order.
    pub singleton_rows: Vec<usize>,
    /// Rank of the retained dummy design, including the constant.
    pub absorbed_rank: usize,
    /// Distinct entity count after recursive singleton removal.
    pub entities: usize,
    /// Number of distinct retained dates, including when only entities are absorbed.
    pub periods: usize,
    /// True if date indicators contributed to the within transformation.
    pub time_effects: bool,
    /// Connected components of the retained two-way design, or one per entity
    /// when absorbing entities alone.
    pub components: usize,
    /// Largest number of full demeaning sweeps required by any input column.
    pub iterations: usize,
    /// Largest absolute remaining group mean divided by the maximum absolute
    /// transformed entry in its column. A zero column contributes zero.
    pub max_relative_mean: f64,
}

/// Estimated within slopes and a record of the absorbed effects.
///
/// All row-level vectors follow `panel.rows`. Use those indices to rejoin
/// the input, or pass the intact fit to [`crate::panel_dependence()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeFit {
    /// Regression on the transformed retained sample. Rank and residual
    /// degrees of freedom include the absorbed design.
    pub fit: LinearFit,
    /// Retained rows, excluded singletons, effect counts and convergence.
    pub panel: PanelSummary,
    /// Entity codes in retained residual order, excluding pruned singletons.
    pub entities: Vec<i32>,
    /// Fiscal period codes in retained residual order. Calendar gaps are preserved.
    pub periods: Vec<i32>,
    /// Absolute roundoff tolerance for each retained residual, in outcome units.
    pub residual_tolerances: Vec<f64>,
}

/// Estimate slopes after absorbing entity and optionally date fixed effects.
///
/// Recursively remove singleton groups and alternate orthogonal projections
/// on the retained sample. A complete sweep must leave every group mean at
/// most eight machine epsilons times the largest absolute transformed value
/// in its column.
/// At most 10,000 sweeps are allowed. A transformed column with maximum
/// magnitude at most `8 × ε × N` times its maximum after the first entity
/// sweep is numerically absorbed, where N is the retained sample size and ε
/// is machine epsilon. Returned residuals follow input order.
///
/// # Arguments
///
/// * `x` - Finite row-major predictors. The flat input must have exactly
///   `y.len() × spec.names.len()` entries. Order columns by name. Omit the
///   intercept and regressors absorbed by the specified effects. Retained within
///   columns must be linearly independent.
/// * `y` - One finite outcome per predictor row, in the same order as both panel
///   key vectors. Use common outcome units across entities. The retained sample
///   must have more rows than the combined slope and effect rank.
/// * `spec` - [`crate::FeSpec`] assigns one unique entity–period key per input
///   row and chooses entity or two-way absorption. Choose classical,
///   entity-clustered or entity–period-clustered CR0 or CR1 inference and an
///   interval coverage in (0, 1). Two-way clustering uses both retained keys
///   even without date effects.
///
/// # Returns
///
/// A within regression with one slope per name. Residuals, keys and tolerances
/// follow `panel.rows`, the zero-based retained input indices. The
/// complementary `panel.singleton_rows` identifies exclusions. Absorbed
/// intercepts have no separate coefficient entries.
///
/// # Errors
///
/// Returns a validation error for incompatible dimensions, duplicate keys,
/// unsupported inference, indefinite two-way covariance, empty or unidentifiable
/// samples, or invalid values.
/// Returns a computation error when projections fail to converge or numerical
/// results cannot be represented.
///
/// # References
///
/// - Gaure (2013). [OLS with multiple high dimensional category
///   variables](https://doi.org/10.1016/j.csda.2013.03.024). The alternating
///   projection method underlies the two-way transformation.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{Covariance, FeSpec, PanelIndex, fixed_effects, panel_dependence};
///
/// // Entity 9 contributes a single observation at input index 1.
/// let spec = FeSpec {
///     names: vec!["volume".into()],
///     panel: PanelIndex {
///         entities: vec![2, 9, 1, 2, 1, 2, 1],
///         periods: vec![1, 1, 1, 2, 2, 3, 3],
///         time_effects: false,
///     },
///     covariance: Covariance::Classical,
///     level: 0.95,
/// };
/// let x = [1., 4., 3., 2., 4., 4., 1.];
/// let y = [2., 7., 2., 3., 5., 3., 1.];
/// let fit = fixed_effects(&x, &y, &spec)?;
/// assert_eq!(fit.panel.rows, [0, 2, 3, 4, 5, 6]);
/// assert_eq!(fit.panel.singleton_rows, [1]);
/// assert_eq!(fit.entities, [2, 1, 2, 1, 2, 1]);
/// let dependence = panel_dependence(&fit)?;
/// assert_eq!(dependence.pairs[0].overlap, 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn fixed_effects(x: &[f64], y: &[f64], spec: &FeSpec) -> Result<FeFit> {
    let width = spec.names.len();
    if width == 0
        || y.len() <= width.saturating_add(1)
        || y.len().checked_mul(width) != Some(x.len())
        || spec.panel.entities.len() != y.len()
        || spec.panel.periods.len() != y.len()
    {
        return Err(Error::Validation(
            "Fixed effects require aligned panel rows, named columns and positive residual degrees of freedom".into(),
        ));
    }
    crate::check_level(spec.level)?;
    crate::check_names(&spec.names, true)?;
    if spec.covariance != Covariance::Classical && !spec.covariance.clustered() {
        return Err(Error::Validation(
            "Fixed effects require classical or clustered covariance".into(),
        ));
    }
    crate::check_workspace(
        y.len().saturating_mul(
            (width + 1)
                .saturating_mul(2)
                .saturating_add(GRAPH_ELEMENTS_PER_ROW),
        ),
    )?;
    let mut columns: Vec<_> = columns_of(x, width).collect();
    columns.push(y.to_vec());
    let panel = absorb(&mut columns, &spec.panel)?;
    let design = row_major(&columns[..width]);
    let outcome = std::mem::take(&mut columns[width]);
    drop(columns);
    let codes = |labels: &[i32]| panel.rows.iter().map(|&i| labels[i]).collect();
    let linear_spec = LinearSpec {
        periods: None,
        names: spec.names.clone(),
        intercept: false,
        covariance: spec.covariance,
        level: spec.level,
        weights: None,
        clusters: spec
            .covariance
            .clustered()
            .then(|| codes(&spec.panel.entities)),
        other_clusters: spec
            .covariance
            .two_way()
            .then(|| codes(&spec.panel.periods)),
    };
    let fit = linear::fit(
        &design,
        &outcome,
        &linear_spec,
        panel.absorbed_rank,
        &panel.rows,
    )?;
    // Retain the local scales before dropping the within-transformed design.
    // Other issuers and nonoverlapping dates can have very different magnitudes.
    let factor = 8.0 * f64::EPSILON * fit.n_obs as f64;
    let residual_tolerances = design
        .chunks_exact(width)
        .zip(&outcome)
        .map(|(row, y)| {
            let scale = row
                .iter()
                .zip(&fit.coefficients)
                .map(|(x, beta)| (x * beta).abs())
                .fold(y.abs(), f64::max);
            if !scale.is_finite() {
                return Err(Error::Computation(
                    "Unrepresentable panel residual scale".into(),
                ));
            }
            Ok(factor * scale)
        })
        .collect::<Result<_>>()?;
    Ok(FeFit {
        entities: linear_spec
            .clusters
            .unwrap_or_else(|| codes(&spec.panel.entities)),
        periods: linear_spec
            .other_clusters
            .unwrap_or_else(|| codes(&spec.panel.periods)),
        residual_tolerances,
        fit,
        panel,
    })
}

/// Split a validated row-major design into columns for absorption.
pub(crate) fn columns_of(matrix: &[f64], width: usize) -> impl Iterator<Item = Vec<f64>> + '_ {
    (0..width).map(move |j| matrix.iter().skip(j).step_by(width).copied().collect())
}

/// Restore model matrix layout after jointly projecting aligned columns.
pub(crate) fn row_major(columns: &[Vec<f64>]) -> Vec<f64> {
    let n = columns.first().map_or(0, Vec::len);
    let mut matrix = Vec::with_capacity(n * columns.len());
    for i in 0..n {
        matrix.extend(columns.iter().map(|column| column[i]));
    }
    matrix
}

/// Sort only the index. DiD needs the original grid before any FE exclusions.
pub(crate) fn sorted_rows(entities: &[i32], periods: &[i32]) -> Result<Vec<usize>> {
    if entities.is_empty() || entities.len() != periods.len() {
        return Err(Error::Validation(
            "Panel entity and period codes must have equal nonzero lengths".into(),
        ));
    }
    crate::check_workspace(entities.len())?;
    let key = |&i: &usize| (entities[i], periods[i]);
    let mut rows: Vec<_> = (0..entities.len()).collect();
    rows.sort_unstable_by_key(key);
    if let Some(pair) = rows.windows(2).find(|pair| key(&pair[0]) == key(&pair[1])) {
        let (entity, period) = key(&pair[0]);
        return Err(Error::Validation(format!(
            "Duplicate panel key for entity {entity} and period {period}"
        )));
    }
    Ok(rows)
}

// Each observation is an edge between an entity and a period. Adjacency
// lists follow key order, so the summation order is independent of input order.
struct Incidence {
    groups: Vec<Vec<usize>>,
    edges: Vec<[usize; 2]>,
    entity_count: usize,
}

impl Incidence {
    fn new(panel: &PanelIndex) -> Result<Self> {
        let rows = sorted_rows(&panel.entities, &panel.periods)?;
        let mut groups: Vec<Vec<usize>> = rows
            .chunk_by(|&a, &b| panel.entities[a] == panel.entities[b])
            .map(<[usize]>::to_vec)
            .collect();
        let entity_count = groups.len();
        let mut periods = BTreeMap::<i32, Vec<usize>>::new();
        for row in rows {
            periods.entry(panel.periods[row]).or_default().push(row);
        }
        groups.extend(periods.into_values());
        let mut edges = vec![[0; 2]; panel.entities.len()];
        for (node, group) in groups.iter().enumerate() {
            let axis = usize::from(node >= entity_count);
            for &row in group {
                edges[row][axis] = node;
            }
        }
        Ok(Self {
            groups,
            edges,
            entity_count,
        })
    }

    // Only absorbed groups can trigger pruning. Each group enters the work
    // list at most once, including long cascades on sparse panels.
    fn retained(&self, time_effects: bool) -> Vec<bool> {
        let mut degree: Vec<_> = self.groups.iter().map(Vec::len).collect();
        let active = if time_effects {
            self.groups.len()
        } else {
            self.entity_count
        };
        let mut queue: Vec<_> = (0..active).filter(|&i| degree[i] == 1).collect();
        let mut keep = vec![true; self.edges.len()];
        while let Some(node) = queue.pop() {
            if let Some(&row) = self.groups[node].iter().find(|&&row| keep[row]) {
                keep[row] = false;
                for neighbor in self.edges[row] {
                    degree[neighbor] -= 1;
                    if neighbor < active && degree[neighbor] == 1 {
                        queue.push(neighbor);
                    }
                }
            }
        }
        keep
    }

    fn components(&self, keep: &[bool]) -> usize {
        let mut visited = vec![false; self.groups.len()];
        let mut stack = Vec::new();
        let mut count = 0;
        for start in 0..self.entity_count {
            if visited[start] || !self.groups[start].iter().any(|&row| keep[row]) {
                continue;
            }
            count += 1;
            stack.push(start);
            visited[start] = true;
            while let Some(node) = stack.pop() {
                for &row in &self.groups[node] {
                    if keep[row] {
                        for neighbor in self.edges[row] {
                            if !visited[neighbor] {
                                visited[neighbor] = true;
                                stack.push(neighbor);
                            }
                        }
                    }
                }
            }
        }
        count
    }
}

/// Apply exactly the same retained rows and projection to every model column,
/// including the endogenous and instrument columns in panel IV.
pub(crate) fn absorb(columns: &mut [Vec<f64>], panel: &PanelIndex) -> Result<PanelSummary> {
    if columns.is_empty() || columns.iter().any(|c| c.len() != panel.entities.len()) {
        return Err(Error::Validation(
            "Panel columns must have one observation per entity-period pair".into(),
        ));
    }
    crate::check_workspace(
        panel
            .entities
            .len()
            .saturating_mul(columns.len().saturating_add(GRAPH_ELEMENTS_PER_ROW)),
    )?;
    for (column, values) in columns.iter().enumerate() {
        if let Some(row) = values.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "Nonfinite panel input in column {column} at row {row}"
            )));
        }
    }
    let mut graph = Incidence::new(panel)?;
    let keep = graph.retained(panel.time_effects);
    let (rows, singleton_rows): (Vec<_>, Vec<_>) = (0..keep.len()).partition(|&i| keep[i]);
    if rows.is_empty() {
        return Err(Error::Validation(
            "No panel observations remain after singleton pruning".into(),
        ));
    }

    // Remap the sorted group lists into the compacted input order. Each
    // remaining group appears in exactly one projection per sweep.
    let mut compact = vec![0; keep.len()];
    for (i, &row) in rows.iter().enumerate() {
        compact[row] = i;
    }
    let entities = graph.groups[..graph.entity_count]
        .iter()
        .filter(|group| group.iter().any(|&row| keep[row]))
        .count();
    let components = if panel.time_effects {
        graph.components(&keep)
    } else {
        entities
    };
    for group in &mut graph.groups {
        group.retain(|&row| keep[row]);
        for row in group {
            *row = compact[*row];
        }
    }
    graph.groups.retain(|group| !group.is_empty());
    let periods = graph.groups.len() - entities;
    let absorbed_rank = if panel.time_effects {
        entities + periods - components
    } else {
        graph.groups.truncate(entities);
        entities
    };
    let mut iterations = 0;
    let mut max_relative_mean = 0.0_f64;
    for column in columns {
        // Original indices increase, so compaction never overwrites unread data.
        for (i, &row) in rows.iter().enumerate() {
            column[i] = column[row];
        }
        column.truncate(rows.len());
        let (sweeps, error) = project(column, &graph.groups, entities, MAX_ITERATIONS)?;
        iterations = iterations.max(sweeps);
        max_relative_mean = max_relative_mean.max(error);
    }
    Ok(PanelSummary {
        rows,
        singleton_rows,
        absorbed_rank,
        entities,
        periods,
        time_effects: panel.time_effects,
        components,
        iterations,
        max_relative_mean,
    })
}

fn demean(values: &mut [f64], groups: &[Vec<usize>], work: &mut Vec<f64>) -> Result<()> {
    for group in groups {
        // Remove a same-sign group offset before averaging. At a large
        // common level, rounding the unshifted mean can erase within variation.
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for &i in group {
            low = low.min(values[i]);
            high = high.max(values[i]);
        }
        let origin = 0.0_f64.clamp(low, high);
        work.clear();
        work.extend(group.iter().map(|&i| values[i] - origin));
        let shift = mean(work)?.unwrap_or_default();
        for (&i, &x) in group.iter().zip(work.iter()) {
            values[i] = x - shift;
            if !values[i].is_finite() {
                return Err(Error::Computation(
                    "Fixed-effect centering exceeded the finite numeric range".into(),
                ));
            }
        }
    }
    Ok(())
}

fn group_error(
    values: &[f64],
    groups: &[Vec<usize>],
    scale: f64,
    work: &mut Vec<f64>,
) -> Result<f64> {
    let mut error = 0.0_f64;
    for group in groups {
        work.clear();
        work.extend(group.iter().map(|&i| values[i]));
        error = error.max(mean(work)?.unwrap_or_default().abs() / scale);
    }
    Ok(error)
}

fn project(
    values: &mut [f64],
    groups: &[Vec<usize>],
    entities: usize,
    limit: usize,
) -> Result<(usize, f64)> {
    let n = values.len();
    let mut work = Vec::new();
    let mut within_scale = 0.0;
    let mut error = 0.0_f64;
    let (units, dates) = groups.split_at(entities);
    let mut prev_g: Vec<f64> = Vec::new();
    let mut prev_r: Vec<f64> = Vec::new();
    let mut trial = Vec::new();
    for sweep in 1..=limit {
        let mut step = values.to_vec();
        demean(&mut step, units, &mut work)?;
        if sweep == 1 {
            within_scale = crate::max_abs(&step);
        }
        demean(&mut step, dates, &mut work)?;
        let scale = crate::max_abs(&step);
        // A column wholly spanned by both sets of effects can approach zero
        // asymptotically on an unbalanced panel. Do not let downstream column
        // scaling turn numerical noise into an identifiable regressor.
        if scale <= (8.0 * f64::EPSILON * n as f64) * within_scale {
            values.fill(0.0);
            return Ok((sweep, 0.0));
        }
        error = group_error(&step, units, scale, &mut work)?
            .max(group_error(&step, dates, scale, &mut work)?);
        if error <= TOLERANCE {
            values.copy_from_slice(&step);
            return Ok((sweep, error));
        }
        let r: Vec<f64> = step.iter().zip(values.iter()).map(|(g, v)| g - v).collect();
        let mut accepted = false;
        if sweep >= 2 {
            let mut denom = 0.0_f64;
            let mut numer = 0.0_f64;
            let mut r_norm = 0.0_f64;
            for (&ri, &rpi) in r.iter().zip(&prev_r) {
                let di = ri - rpi;
                denom = di.mul_add(di, denom);
                numer = ri.mul_add(di, numer);
                r_norm = ri.mul_add(ri, r_norm);
            }
            if denom.is_finite() && r_norm > 0.0 && denom > 1e-30 * r_norm {
                let alpha = numer / denom;
                if alpha.is_finite() && alpha.abs() <= 1e3 {
                    trial.clear();
                    trial.extend(
                        step.iter()
                            .zip(&prev_g)
                            .map(|(&si, &pgi)| si - alpha * (si - pgi)),
                    );
                    let cand_scale = crate::max_abs(&trial);
                    if cand_scale.is_finite() && cand_scale > 0.0 {
                        let cand_err = group_error(&trial, units, cand_scale, &mut work)?
                            .max(group_error(&trial, dates, cand_scale, &mut work)?);
                        if cand_err.is_finite() && cand_err < error {
                            error = cand_err;
                            accepted = true;
                        }
                    }
                }
            }
        }
        if accepted {
            values.copy_from_slice(&trial);
            if error <= TOLERANCE {
                return Ok((sweep, error));
            }
        } else {
            values.copy_from_slice(&step);
        }
        prev_g = step;
        prev_r = r;
    }
    Err(Error::Computation(format!(
        "Fixed effects did not converge after {limit} sweeps (relative mean {error:e})"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insufficient_sweeps_produce_an_error() {
        let groups = vec![vec![0, 1], vec![2, 3, 4], vec![0, 2], vec![1, 3], vec![4]];
        let mut values = [1.0, 3.0, 4.0, 2.0, 8.0];
        let error = project(&mut values, &groups, 2, 1).unwrap_err();
        assert!(
            matches!(error, Error::Computation(message) if message.contains("did not converge"))
        );
    }

    #[test]
    fn large_group_offsets_do_not_erase_within_variation() {
        let mut values = [1e16, 1e16 + 2.0, -1e16, -1e16 + 2.0];
        let groups = vec![vec![0, 1], vec![2, 3]];
        project(&mut values, &groups, 2, 1).unwrap();
        assert_eq!(values, [-1.0, 1.0, -1.0, 1.0]);
    }
}
