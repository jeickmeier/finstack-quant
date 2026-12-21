//! Cross-sectional statistics of simulated or captured paths.

use finstack_quant_core::math::stats::{mean_var, quantile_sorted};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

/// Paths on one time grid, stored row-major `[path][time][factor]`.
pub struct PathGrid<'a> {
    /// Values in `[path][time][factor]` order.
    pub values: &'a [f64],
    /// Optional `[path][time]` presence mask for ragged paths that stop
    /// before the horizon; `None` when every path is observed at every time.
    pub observed: Option<&'a [bool]>,
    /// Number of stored paths.
    pub paths: usize,
    /// Grid times in years.
    pub times: &'a [f64],
    /// Name of each state factor, in state order.
    pub factor_names: &'a [String],
}

/// Cross-sectional statistics of every factor at every grid time.
///
/// One row per factor and time, factors in state order and times in grid
/// order. Each row reads the paths observed at that time; two running columns
/// read the paths up to and including it, so a factor's last row summarizes
/// the whole run: `min_to_date` is the lowest value any path has reached and
/// `share_below_zero_to_date` the share of all paths that have gone below zero
/// at least once.
///
/// # Arguments
///
/// * `grid` - The paths, their grid and an optional presence mask.
/// * `quantiles` - Probabilities in `[0, 1]` of the cross-sectional quantiles
///   to add, each as a column `q` plus its percentage (`0.25` gives `q25`).
///   Quantiles interpolate linearly between order statistics. May be empty.
///
/// # Returns
///
/// A table with columns `factor`, `time`, `count` (paths observed),
/// `mean`, `std_dev` (sample standard deviation; null below two paths),
/// `min`, `max`, `share_below_zero`, `min_to_date`,
/// `share_below_zero_to_date` and one column per quantile. Statistics of a
/// time no path reaches are null.
///
/// # Errors
///
/// Returns a validation error when the buffer or mask disagrees with the grid
/// dimensions, a quantile is outside `[0, 1]` or repeated, and the non-finite
/// errors of the core statistics.
pub fn path_statistics(grid: &PathGrid<'_>, quantiles: &[f64]) -> Result<TableEnvelope> {
    let times = grid.times.len();
    let dim = grid.factor_names.len();
    let paths = grid.paths;
    let points = paths.checked_mul(times);
    if times == 0
        || dim == 0
        || points.and_then(|n| n.checked_mul(dim)) != Some(grid.values.len())
        || grid.observed.is_some_and(|mask| Some(mask.len()) != points)
    {
        return Err(Error::Validation(
            "path statistics: values, mask and grid dimensions disagree".into(),
        ));
    }
    let labels = quantiles
        .iter()
        .map(|&p| {
            if !p.is_finite() || !(0.0..=1.0).contains(&p) {
                return Err(Error::Validation(format!(
                    "statistics quantile must be in [0, 1], got {p}"
                )));
            }
            // Percent label rounded at 1e-9 so 0.07 reads `q7`, not `q7.000000000000001`.
            Ok(format!("q{}", (p * 100.0 * 1e9).round() / 1e9))
        })
        .collect::<Result<Vec<_>>>()?;
    if labels
        .iter()
        .enumerate()
        .any(|(index, label)| labels[..index].contains(label))
    {
        return Err(Error::Validation(
            "statistics quantiles must be distinct".into(),
        ));
    }
    let observed = |p: usize, s: usize| grid.observed.is_none_or(|mask| mask[p * times + s]);
    let rows = dim * times;
    let mut factor = Vec::with_capacity(rows);
    let mut time = Vec::with_capacity(rows);
    let mut count = Vec::with_capacity(rows);
    let mut mean = Vec::with_capacity(rows);
    let mut std_dev = Vec::with_capacity(rows);
    let mut min = Vec::with_capacity(rows);
    let mut max = Vec::with_capacity(rows);
    let mut below = Vec::with_capacity(rows);
    let mut min_to_date = Vec::with_capacity(rows);
    let mut below_to_date = Vec::with_capacity(rows);
    let mut quantile_values = vec![Vec::with_capacity(rows); quantiles.len()];
    let mut cross_section = Vec::with_capacity(paths);
    for f in 0..dim {
        let mut ever_below = vec![false; paths];
        let mut running_min: Option<f64> = None;
        for (s, &t) in grid.times.iter().enumerate() {
            cross_section.clear();
            for (p, flag) in ever_below.iter_mut().enumerate() {
                if observed(p, s) {
                    let value = grid.values[(p * times + s) * dim + f];
                    cross_section.push(value);
                    *flag |= value < 0.0;
                }
            }
            let (m, var) = mean_var(&cross_section)?;
            cross_section.sort_by(f64::total_cmp);
            let low = cross_section.first().copied();
            if let Some(low) = low {
                running_min = Some(running_min.map_or(low, |current| current.min(low)));
            }
            let n = cross_section.len();
            factor.push(grid.factor_names[f].clone());
            time.push(t);
            count.push(u32::try_from(n).map_err(|_| {
                Error::Validation("path statistics: path count exceeds u32".into())
            })?);
            mean.push(m);
            std_dev.push(var.map(f64::sqrt));
            min.push(low);
            max.push(cross_section.last().copied());
            below.push(
                (n > 0)
                    .then(|| cross_section.iter().filter(|v| **v < 0.0).count() as f64 / n as f64),
            );
            min_to_date.push(running_min);
            below_to_date
                .push((paths > 0).then(|| {
                    ever_below.iter().filter(|flag| **flag).count() as f64 / paths as f64
                }));
            for (column, &p) in quantile_values.iter_mut().zip(quantiles) {
                column.push(quantile_sorted(&cross_section, p)?);
            }
        }
    }
    let mut columns = vec![
        TableColumn::new("factor", TableColumnData::String(factor)),
        TableColumn::new("time", TableColumnData::Float64(time)),
        TableColumn::new("count", TableColumnData::UInt32(count)),
        TableColumn::new("mean", TableColumnData::NullableFloat64(mean)),
        TableColumn::new("std_dev", TableColumnData::NullableFloat64(std_dev)),
        TableColumn::new("min", TableColumnData::NullableFloat64(min)),
        TableColumn::new("max", TableColumnData::NullableFloat64(max)),
        TableColumn::new("share_below_zero", TableColumnData::NullableFloat64(below)),
        TableColumn::new("min_to_date", TableColumnData::NullableFloat64(min_to_date)),
        TableColumn::new(
            "share_below_zero_to_date",
            TableColumnData::NullableFloat64(below_to_date),
        ),
    ];
    for (label, values) in labels.into_iter().zip(quantile_values) {
        columns.push(TableColumn::new(
            label,
            TableColumnData::NullableFloat64(values),
        ));
    }
    TableEnvelope::new(columns, Default::default())
}
