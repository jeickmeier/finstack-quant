//! Joint orthogonal projection on arbitrary categorical designs.
//!
//! Peel singleton levels across all dimensions before constructing the
//! retained dummy matrix. Its numerical rank charges redundant levels only
//! once against residual degrees of freedom.

use super::estimation::{StaticPanelData, Transformed};
use crate::{check_work, check_workspace, map_core_numeric, max_abs};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{BoundedSvd, RankCutoff, SvdOptions},
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Rank, support and precision of the joint dummy projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CategoricalAbsorption {
    /// Original zero-based indices removed by recursively peeling singleton levels.
    pub singleton_rows: Vec<usize>,
    /// Number of retained indicators before rank reduction, including redundant levels.
    pub dummy_columns: usize,
    /// Numerical rank of the retained dummy matrix, including the common constant.
    pub rank: usize,
    /// False for the direct thin-SVD projection, which needs no iterative acceleration.
    pub accelerated: bool,
    /// Maximum absolute residual group mean relative to its projected column magnitude.
    pub max_relative_mean: f64,
}

// Each level tracks its size and the XOR of its remaining row indices.
// When its size reaches one, that XOR is the remaining singleton's index.
#[derive(Default)]
struct Level {
    count: usize,
    indices: usize,
    column: usize,
}

pub(super) fn absorb(data: &StaticPanelData, effects: &[Vec<i32>]) -> Result<Transformed> {
    let n = data.y.len();
    if effects.iter().any(|axis| axis.len() != n) {
        return Err(Error::Validation(
            "each categorical effect must cover every input row".into(),
        ));
    }
    check_workspace(n.saturating_mul(effects.len()).saturating_mul(16))?;
    let mut levels: Vec<BTreeMap<i32, Level>> = Vec::new();
    let mut pending = Vec::new();
    for axis in effects {
        let mut map = BTreeMap::<i32, Level>::new();
        for (i, &code) in axis.iter().enumerate() {
            let level = map.entry(code).or_default();
            level.count += 1;
            level.indices ^= i;
        }
        pending.extend(map.values().filter(|l| l.count == 1).map(|l| l.indices));
        levels.push(map);
    }
    let mut removed = vec![false; n];
    while let Some(i) = pending.pop() {
        if removed[i] {
            continue;
        }
        removed[i] = true;
        for (map, axis) in levels.iter_mut().zip(effects) {
            let level = map
                .get_mut(&axis[i])
                .ok_or_else(|| Error::Internal("missing categorical level".into()))?;
            level.indices ^= i;
            level.count -= 1;
            if level.count == 1 {
                pending.push(level.indices);
            }
        }
    }
    let mut d = 0;
    for level in levels
        .iter_mut()
        .flat_map(|map| map.values_mut())
        .filter(|l| l.count > 0)
    {
        level.column = d;
        d += 1;
    }
    let (rows, singleton_rows): (Vec<_>, Vec<_>) = (0..n).partition(|&i| !removed[i]);
    let m = rows.len();
    let k = data.names.len();
    if m <= k + 1 {
        return Err(Error::Validation(
            "insufficient support after categorical singleton removal".into(),
        ));
    }
    let size = m.saturating_mul(d);
    check_workspace(size.saturating_mul(8))?;
    check_work(
        size.saturating_mul(m.min(d).saturating_add(k + 1)),
        "categorical dummy projection",
    )?;
    let mut matrix = DMatrix::zeros(m, d);
    let mut members = vec![Vec::new(); d];
    for (r, &i) in rows.iter().enumerate() {
        for (map, axis) in levels.iter().zip(effects) {
            let column = map[&axis[i]].column;
            matrix[(r, column)] = 1.0;
            members[column].push(r);
        }
    }
    let svd = BoundedSvd::compute(
        matrix,
        SvdOptions {
            compute_v_t: false,
            ..SvdOptions::thin()
        },
    )
    .map_err(|err| map_core_numeric("categorical dummy SVD", err))?;
    let rank = svd.rank(RankCutoff::MaxDimEps { factor: 8.0 });
    if m <= rank + k {
        return Err(Error::Validation(
            "categorical effects leave no residual degrees of freedom".into(),
        ));
    }
    let u = svd
        .u()
        .ok_or_else(|| Error::Internal("missing categorical singular vectors".into()))?;
    let mut max_relative_mean = 0.0_f64;
    let mut project = |mut column: Vec<f64>| -> Result<Vec<f64>> {
        // Every effect block spans a constant. Remove the common level
        // first so that rank decisions depend on variation about that level.
        let origin = column[0];
        for v in &mut column {
            *v -= origin;
        }
        let scale = max_abs(&column);
        // Orthogonalize twice to suppress residual projection roundoff.
        for _ in 0..2 {
            for basis in u.column_iter().take(rank) {
                let dot = scaled_dot(basis.as_slice(), &column)?;
                for (v, b) in column.iter_mut().zip(basis.iter()) {
                    *v -= dot * b;
                }
            }
        }
        let norm = max_abs(&column);
        if norm <= 8.0 * f64::EPSILON * m as f64 * scale {
            column.fill(0.0);
        } else {
            for group in &members {
                let residual = neumaier_sum(group.iter().map(|&i| column[i]))?;
                max_relative_mean =
                    max_relative_mean.max(residual.abs() / group.len() as f64 / norm);
            }
        }
        Ok(column)
    };
    let y = project(rows.iter().map(|&i| data.y[i]).collect())?;
    let mut x = vec![0.0; m * k];
    for j in 0..k {
        let column = project(rows.iter().map(|&i| data.x[i][j]).collect())?;
        if max_abs(&column) == 0.0 {
            return Err(Error::Validation(format!(
                "{} is fully absorbed",
                data.names[j]
            )));
        }
        for (row, value) in x.chunks_exact_mut(k).zip(column) {
            row[j] = value;
        }
    }
    if max_relative_mean > 64.0 * f64::EPSILON * m.max(d) as f64 {
        return Err(Error::Computation(
            "categorical projection left material group means".into(),
        ));
    }
    Ok(Transformed {
        x,
        y,
        names: data.names.clone(),
        source_rows: rows.iter().map(|&i| vec![i]).collect(),
        absorption: Some(CategoricalAbsorption {
            singleton_rows,
            dummy_columns: d,
            rank,
            accelerated: false,
            max_relative_mean,
        }),
        ..Default::default()
    })
}
