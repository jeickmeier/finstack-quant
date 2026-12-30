//! Selected Leontief columns and grouped output using sparse M-matrix LU.
//!
//! For nonnegative A, I−A is a Z-matrix. Positive elimination pivots are
//! equivalent to positive leading principal minors and characterize a
//! nonsingular M-matrix. This gives both a productivity check and a reusable
//! factorization in natural sector order. See Berman and Plemmons (1994),
//! *Nonnegative Matrices in the Mathematical Sciences*, chapter 6.

use finstack_quant_core::{
    Error, Result,
    math::{MAX_WORKSPACE_BYTES, summation::NeumaierAccumulator},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::ops::Bound::{Excluded, Unbounded};

/// One nonzero technical coefficient in supplier-by-purchaser orientation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseIoEdge {
    /// Zero-based row in the sector order.
    pub supplier: usize,
    /// Zero-based column in the sector order.
    pub purchaser: usize,
    /// Positive intermediate input per unit of purchaser output, in common table units.
    pub value: f64,
}

/// Request for sparse unit-demand or unit-cost responses.
/// Enter coefficients per unit of purchaser output. Omit zero entries.
/// The solver checks productivity while factoring the system in sector order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseIoSpec {
    /// Unique nonblank sector labels in coefficient and solution order.
    pub sectors: Vec<String>,
    /// Distinct nonzero entries of the nonnegative technical matrix A.
    pub coefficients: Vec<SparseIoEdge>,
    /// Nonempty list of distinct zero-based sector indices in shock order.
    /// Omit to solve all columns, in the original sector order.
    pub columns: Option<Vec<usize>>,
    /// Solve the price dual (I−A)ᵀ instead of the demand system I−A.
    pub transpose: bool,
    /// Omit individual sector values, retaining sums by group.
    pub aggregate_only: bool,
    /// Maximum simultaneous right-hand sides, from one through `u32::MAX`.
    /// Smaller blocks reduce temporary storage without changing shock order.
    pub block_size: usize,
    /// One nonblank group per sector. Labels are trimmed and grouped in
    /// first-occurrence order. Omit for the single group "total".
    pub groups: Option<Vec<String>>,
}

/// Responses and numerical diagnostics. Columns index shocks, rows index effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseIoFit {
    /// Original sector labels indexing response vectors and the requested shock columns.
    pub sectors: Vec<String>,
    /// Zero-based shock indices in request order, or all indices in sector order.
    pub columns: Vec<usize>,
    /// Whether the requested inverse is the price dual.
    pub transpose: bool,
    /// Unit response by requested column then affected sector. Empty for aggregate-only requests.
    pub values: Vec<Vec<f64>>,
    /// Group axis in first appearance order.
    pub groups: Vec<String>,
    /// Sums of sector responses by requested column then group.
    pub totals: Vec<Vec<f64>>,
    /// True when grouped responses were computed using adjoint indicator solves.
    pub dual_aggregation: bool,
    /// Maximum absolute equation error per solved right-hand side, by group
    /// for adjoint aggregation and by requested column otherwise.
    pub residuals: Vec<f64>,
    /// Maximum number of right-hand sides solved together.
    pub block_size: usize,
    /// Stored combined LU entries including the diagonal.
    pub factor_nonzeros: usize,
    /// Entries created during elimination beyond the pattern of I−A.
    pub fill_nonzeros: usize,
    /// Conservative storage charge for LU rows and entries, in bytes.
    pub factor_bytes: usize,
    /// Conservative live workspace charge including host copies, in bytes.
    pub workspace_bytes: usize,
}

fn invalid(msg: &str) -> Error {
    Error::Validation(format!("sparse input-output: {msg}"))
}

// Conservative B-tree charge includes allocator and internal nodes. Charge
// host copies at wire-sized rates, keeping identical limits on wasm32.
const ENTRY_BYTES: usize = 384;
const ROW_BYTES: usize = 64;
struct Budget<'a> {
    bytes: usize,
    work: &'a Cell<usize>,
}
impl Budget<'_> {
    fn reserve(&mut self, n: usize, unit: usize) -> Result<()> {
        self.bytes = self.bytes.saturating_add(n.saturating_mul(unit));
        if self.bytes > MAX_WORKSPACE_BYTES {
            return Err(invalid("workspace exceeds the Core byte limit"));
        }
        Ok(())
    }
    fn operations(&self, work: usize) -> Result<()> {
        // Line searches can retry failed solves. Keep charges on every exit.
        self.work.set(self.work.get().saturating_add(work));
        crate::check_work(self.work.get(), "sparse input-output solve")
    }
}

type Row = BTreeMap<usize, f64>;
struct Factors {
    rows: Vec<Row>,
    count: usize,
    fill: usize,
}

impl Factors {
    fn new(n: usize, edges: &[SparseIoEdge], budget: &mut Budget<'_>) -> Result<Self> {
        if n == 0 {
            return Err(invalid("at least one sector is required"));
        }
        budget.reserve(n, ROW_BYTES)?;
        budget.operations(edges.len())?;
        let mut count =
            n.saturating_add(edges.iter().filter(|e| e.supplier != e.purchaser).count());
        budget.reserve(count, ENTRY_BYTES)?;
        budget.operations(count)?;
        let mut rows = vec![Row::new(); n];
        for e in edges {
            if e.supplier >= n || e.purchaser >= n || !(e.value > 0. && e.value.is_finite()) {
                return Err(invalid(
                    "coefficient indices must be in range with positive finite values",
                ));
            }
            if rows[e.supplier].insert(e.purchaser, -e.value).is_some() {
                return Err(invalid("duplicate coefficient"));
            }
        }
        for (i, row) in rows.iter_mut().enumerate() {
            *row.entry(i).or_default() += 1.;
        }
        let initial = count;
        // Left-looking elimination follows only nonzero lower entries. A
        // fill created to the right of the cursor participates in this row.
        for i in 0..n {
            let (completed, remaining) = rows.split_at_mut(i);
            let row = &mut remaining[0];
            let mut cursor = 0;
            while let Some((&k, &entry)) = row.range(cursor..i).next() {
                budget.operations(1)?;
                let pivot = &completed[k];
                let multiplier = entry / pivot[&k];
                if !multiplier.is_finite() {
                    return Err(invalid("ill-conditioned elimination"));
                }
                row.insert(k, multiplier);
                for (&j, &v) in pivot.range((Excluded(k), Unbounded)) {
                    budget.operations(1)?;
                    let slot = match row.entry(j) {
                        Entry::Occupied(e) => e.into_mut(),
                        Entry::Vacant(e) => {
                            budget.reserve(1, ENTRY_BYTES)?;
                            count += 1;
                            e.insert(0.)
                        }
                    };
                    *slot -= multiplier * v;
                    if !slot.is_finite() {
                        return Err(invalid("nonfinite elimination update"));
                    }
                }
                cursor = k + 1;
            }
            if row[&i] <= 64. * f64::EPSILON {
                return Err(invalid(
                    "singular, nonproductive or unresolved technical matrix",
                ));
            }
        }
        Ok(Self {
            rows,
            count,
            fill: count - initial,
        })
    }

    // Both triangular sweeps visit the combined factor once per RHS.
    // Residual verification revisits every original edge and scans the vectors.
    fn solve_work(&self, edges: usize, count: usize) -> usize {
        count.saturating_mul(
            self.rows
                .len()
                .saturating_mul(5)
                .saturating_add(self.count)
                .saturating_add(edges),
        )
    }

    fn solve(&self, x: &mut [f64], width: usize, transpose: bool) {
        // Apply L then U by gathering for demand, and Uᵀ then Lᵀ by
        // scattering for prices. No additional transpose storage is needed.
        for forward in [true, false] {
            for index in 0..self.rows.len() {
                let i = if forward {
                    index
                } else {
                    self.rows.len() - 1 - index
                };
                let row = &self.rows[i];
                if transpose && forward {
                    let diagonal = row[&i];
                    for value in &mut x[i * width..(i + 1) * width] {
                        *value /= diagonal;
                    }
                }
                let lower = forward != transpose;
                let range = if lower {
                    (Unbounded, Excluded(i))
                } else {
                    (Excluded(i), Unbounded)
                };
                for (&j, &a) in row.range(range) {
                    let (to, from) = if transpose { (j, i) } else { (i, j) };
                    for r in 0..width {
                        x[to * width + r] -= a * x[from * width + r];
                    }
                }
                if !transpose && !forward {
                    let diagonal = row[&i];
                    for value in &mut x[i * width..(i + 1) * width] {
                        *value /= diagonal;
                    }
                }
            }
        }
    }
}

fn checked_block(
    f: &Factors,
    edges: &[SparseIoEdge],
    rhs: &[f64],
    transpose: bool,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let n = f.rows.len();
    let width = rhs.len() / n;
    let mut x = rhs.to_vec();
    f.solve(&mut x, width, transpose);
    let mut errors: Vec<_> = x.iter().zip(rhs).map(|(v, b)| v - b).collect();
    for e in edges {
        let (i, j) = if transpose {
            (e.purchaser, e.supplier)
        } else {
            (e.supplier, e.purchaser)
        };
        for r in 0..width {
            errors[i * width + r] -= e.value * x[j * width + r];
        }
    }
    let mut residuals = vec![0_f64; width];
    for (i, v) in errors.into_iter().enumerate() {
        if !v.is_finite() || !x[i].is_finite() {
            return Err(Error::Computation("nonfinite sparse solve".into()));
        }
        residuals[i % width] = residuals[i % width].max(v.abs());
    }
    for (r, &error) in residuals.iter().enumerate() {
        let scale = rhs[r..]
            .iter()
            .step_by(width)
            .fold(1_f64, |a, v| a.max(v.abs()));
        if error > 1e-9 * scale {
            return Err(Error::Computation(
                "unreliable sparse inverse residual".into(),
            ));
        }
    }
    Ok((x, residuals))
}

/// Solve a single internal quantity or price equation on the same sparse factors.
///
/// # Arguments
///
/// * `n` - Number of rows and columns in the technology matrix.
/// * `coefficients` - Positive technical coefficients by row and column.
/// * `rhs` - Finite level changes in sector order.
/// * `transpose` - Apply the transpose of the technology system.
/// * `work` - Cumulative element steps across all trials of the enclosing
///   request. Validation, elimination, substitution and residual checks
///   consume this budget even if the solve fails.
/// * `reserved` - Live caller workspace in f64 elements. Charge sparse factors
///   and fill-in against the remaining Core byte allowance.
pub(crate) fn sparse_solve(
    n: usize,
    coefficients: &[SparseIoEdge],
    rhs: &[f64],
    transpose: bool,
    work: &Cell<usize>,
    reserved: usize,
) -> Result<Vec<f64>> {
    let mut budget = Budget { bytes: 0, work };
    budget.reserve(reserved, size_of::<f64>())?;
    budget.operations(1)?;
    if rhs.len() != n {
        return Err(invalid("right-hand side length"));
    }
    budget.operations(n)?;
    crate::check_finite(rhs)?;
    budget.reserve(n, 64)?;
    budget.reserve(coefficients.len(), 32)?;
    let factors = Factors::new(n, coefficients, &mut budget)?;
    budget.operations(factors.solve_work(coefficients.len(), 1))?;
    Ok(checked_block(&factors, coefficients, rhs, transpose)?.0)
}

fn labels(spec: &SparseIoSpec, budget: &mut Budget<'_>) -> Result<(Vec<String>, Vec<usize>)> {
    let n = spec.sectors.len();
    budget.reserve(n, 1024)?;
    if spec.groups.as_ref().is_some_and(|g| g.len() != n) {
        return Err(invalid("one group per sector required"));
    }
    for text in spec.sectors.iter().chain(spec.groups.iter().flatten()) {
        budget.reserve(text.len(), 32)?;
    }
    crate::check_names(&spec.sectors, false)?;
    let Some(groups) = &spec.groups else {
        return Ok((vec!["total".into()], vec![0; n]));
    };
    let mut labels = Vec::new();
    let mut by_name = BTreeMap::new();
    let mut assignments = Vec::with_capacity(n);
    for label in groups {
        let name = label.trim();
        if name.is_empty() {
            return Err(invalid("empty group label"));
        }
        let index = *by_name.entry(name).or_insert_with(|| {
            labels.push(name.to_string());
            labels.len() - 1
        });
        assignments.push(index);
    }
    Ok((labels, assignments))
}

/// Solve selected inverse columns using one sparse factorization of I−A.
///
/// Aggregation sums response rows in the same table units. An aggregate-only
/// request with fewer groups than columns solves the adjoint on group
/// indicators, avoiding all unrequested sector responses.
///
/// # Arguments
///
/// * `spec` - [`crate::SparseIoSpec`] defines the sector order and one positive
///   coefficient per nonzero supplier–purchaser pair, measured as input
///   per unit of purchaser output. Use zero-based indices for both edges
///   and requested shock columns. Omit columns to solve all shocks. Set
///   `transpose` for the price dual and `aggregate_only` to retain only
///   group sums. Supply one group label per sector or omit groups for one
///   economy-wide total. A positive `block_size` caps simultaneous solves.
///
/// # Returns
///
/// A [`SparseIoFit`] in requested shock order. Each inner response vector
/// follows sector order or group order for totals. Aggregate-only requests
/// return empty `values`. Residuals are indexed by group for the adjoint
/// solve and by shock for the forward solve.
///
/// # References
///
/// Berman and Plemmons (1994), [Nonnegative Matrices in the Mathematical
/// Sciences](https://doi.org/10.1137/1.9781611971262), chapter 6, for the
/// nonsingular M-matrix criterion used to check productivity during elimination.
///
/// # Errors
///
/// Rejects invalid labels, dimensions, entries, indices, nonproductive
/// systems, excessive work or storage including fill, and absolute equation
/// errors above 1e−9 for any indicator or unit shock.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{sparse_io, SparseIoSpec, SparseIoEdge};
///
/// let fit = sparse_io(&SparseIoSpec {
///     sectors: vec!["steel".into(), "cars".into()],
///     coefficients: vec![SparseIoEdge { supplier: 0, purchaser: 1, value: 0.25 }],
///     columns: Some(vec![1]),
///     transpose: false,
///     aggregate_only: false,
///     block_size: 1,
///     groups: None,
/// })?;
/// assert_eq!(fit.columns, [1]);
/// assert_eq!(fit.values[0], [0.25, 1.0]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn sparse_io(spec: &SparseIoSpec) -> Result<SparseIoFit> {
    let n = spec.sectors.len();
    let k = spec.columns.as_ref().map_or(n, Vec::len);
    if k == 0 || k > n || spec.block_size == 0 || spec.block_size > u32::MAX as usize {
        return Err(invalid(
            "supply one or more distinct columns and a positive bounded block size",
        ));
    }
    let work = Cell::new(0);
    let mut budget = Budget {
        bytes: 4096,
        work: &work,
    };
    budget.reserve(spec.coefficients.len(), 512)?;
    budget.reserve(k, 512)?;
    let (groups, membership) = labels(spec, &mut budget)?;
    let columns = spec.columns.clone().unwrap_or_else(|| (0..n).collect());
    let mut seen = BTreeSet::new();
    for &j in &columns {
        if j >= n || !seen.insert(j) {
            return Err(invalid("duplicate or out-of-range column"));
        }
    }
    let g = groups.len();
    let dual = spec.aggregate_only && g < k;
    let count = if dual { g } else { k };
    let block_size = spec.block_size.min(count);
    let cells = if spec.aggregate_only {
        g
    } else {
        n.saturating_add(g)
    };
    // Output and wire copies, three work matrices, grouped accumulators
    // and block diagnostics are live together. Charge before factorization.
    budget.reserve(k.saturating_mul(cells), 128)?;
    budget.reserve(n.saturating_mul(block_size), 48)?;
    budget.reserve(g, 32)?;
    budget.operations(k.saturating_mul(cells))?;
    let factors = Factors::new(n, &spec.coefficients, &mut budget)?;
    budget.operations(factors.solve_work(spec.coefficients.len(), count))?;
    let mut totals = vec![vec![0.; g]; k];
    let mut values = if spec.aggregate_only {
        vec![]
    } else {
        vec![vec![0.; n]; k]
    };
    let mut residuals = Vec::with_capacity(count);
    for first in (0..count).step_by(block_size) {
        let width = block_size.min(count - first);
        let mut rhs = vec![0.; n * width];
        if dual {
            for (i, &j) in membership.iter().enumerate() {
                if (first..first + width).contains(&j) {
                    rhs[i * width + j - first] = 1.;
                }
            }
        } else {
            for r in 0..width {
                rhs[columns[first + r] * width + r] = 1.;
            }
        }
        let (x, errors) =
            checked_block(&factors, &spec.coefficients, &rhs, spec.transpose != dual)?;
        residuals.extend(errors);
        if dual {
            for (row, &j) in totals.iter_mut().zip(&columns) {
                row[first..first + width].copy_from_slice(&x[j * width..(j + 1) * width]);
            }
        } else {
            for r in 0..width {
                let mut sums = vec![NeumaierAccumulator::new(); g];
                for (i, &label) in membership.iter().enumerate() {
                    let v = x[i * width + r];
                    if !spec.aggregate_only {
                        values[first + r][i] = v;
                    }
                    sums[label]
                        .add(v)
                        .map_err(|e| crate::map_core_numeric("sparse totals", e))?;
                }
                for (dest, sum) in totals[first + r].iter_mut().zip(sums) {
                    *dest = sum
                        .get_total()
                        .map_err(|e| crate::map_core_numeric("sparse totals", e))?;
                }
            }
        }
    }
    Ok(SparseIoFit {
        sectors: spec.sectors.clone(),
        columns,
        transpose: spec.transpose,
        values,
        groups,
        totals,
        dual_aggregation: dual,
        residuals,
        block_size,
        factor_nonzeros: factors.count,
        fill_nonzeros: factors.fill,
        factor_bytes: n * ROW_BYTES + factors.count * ENTRY_BYTES,
        workspace_bytes: budget.bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_keep_costs_of_singular_and_successful_sparse_trials() {
        let work = Cell::new(0);
        let singular = [SparseIoEdge {
            supplier: 0,
            purchaser: 0,
            value: 1.,
        }];
        assert!(sparse_solve(1, &singular, &[1.], false, &work, 0).is_err());
        let failed = work.get();
        assert!(failed > 0);
        assert_eq!(sparse_solve(1, &[], &[2.], true, &work, 0).unwrap(), [2.]);
        assert!(work.get() > failed);
        assert!(sparse_solve(1, &[], &[2.], true, &work, 64_000_000).is_err());

        let exhausted = Cell::new(crate::MAX_WORK);
        assert!(sparse_solve(1, &[], &[2.], false, &exhausted, 0).is_err());
        assert!(exhausted.get() > crate::MAX_WORK);
    }
}
