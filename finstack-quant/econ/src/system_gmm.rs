//! [Blundell–Bond](https://doi.org/10.1016/S0304-4076(98)00009-8) system GMM.
//! The collapsed difference estimator uses this same calendar and moment builder.
//!
//! Build the raw instrument columns before any component reduction. Equation
//! rows remain grouped by issuer, with the differenced block first so
//! diagnostics can isolate it after fitting the common slopes.

use crate::{
    DynamicPanelFit, DynamicPanelSpec, check_names, check_work, check_workspace,
    dynamic_panel::{Equations, estimate, invalid},
    panel::sorted_rows,
};
use finstack_quant_core::{
    Error, Result,
    math::linalg::{BoundedSvd, RankCutoff, SvdOptions, rows_of},
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Dynamic panel design, moment pooling, reduction and covariance choices.
///
/// Set `system` to false to retain only differenced equations. Unlike
/// [`crate::dynamic_panel()`], a two-step request can omit the correction
/// and either weighting step can use date-specific moments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemGmmSpec {
    /// Level observations, lag window and one- or two-step estimation choice.
    pub panel: DynamicPanelSpec,
    /// Add one level equation per retained date, instrumented by the previous
    /// outcome change. Requires mean stationarity and level instruments
    /// orthogonal to issuer effects.
    pub system: bool,
    /// Pool dates by lag separately for the difference and level blocks. False
    /// allocates separate moments per eligible date. Controls remain pooled.
    pub collapse: bool,
    /// Number of leading uncentered principal components of unit-norm lag columns
    /// to retain after pooling. If supplied, use one through the raw lag column
    /// count. Null keeps every moment. Controls remain separate.
    pub components: Option<usize>,
    /// Apply Windmeijer's covariance correction. Requires two-step estimation.
    pub windmeijer: bool,
}

/// One instrument column before any principal-component reduction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelInstrument {
    /// Unique source label, including the period for date-specific moments.
    pub name: String,
    /// True for level equations and false for first differences.
    pub level: bool,
    /// Calendar date, or null for pooled lags and strictly exogenous instruments.
    pub period: Option<i32>,
    /// Periods back for the outcome level or difference. Null for a control.
    pub lag: Option<usize>,
    /// Retained equations with available input, including observed zeros.
    pub support: usize,
}

/// Common dynamic slopes and diagnostics with a traceable moment design.
///
/// Compare `raw_instruments` before reduction with `estimate.instruments`
/// after reduction. The latter determines overidentification degrees of freedom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemGmmFit {
    /// Selected estimate and diagnostics. Rows and serial tests refer to differences only.
    pub estimate: DynamicPanelFit,
    /// Level errors in retained date order, empty for difference GMM.
    pub level_residuals: Vec<f64>,
    /// Instrument order before reduction, lag columns followed by control columns.
    pub raw_instruments: Vec<PanelInstrument>,
    /// Raw lag columns by retained components, including column normalization.
    /// Multiply the original lag matrix by this matrix to reproduce the scores.
    /// Absent when `components` was omitted. Control columns have no loadings.
    pub loadings: Option<Vec<Vec<f64>>>,
    /// Whether the reported two-step covariance includes the finite-sample correction.
    pub windmeijer: bool,
}

/// Estimate difference or system GMM for a panel with one predetermined outcome lag.
///
/// First differences use lagged levels starting at least two periods back.
/// The system adds level equations at the same dates using the previous
/// outcome change. This requires mean stationarity and orthogonality of the
/// level instruments to issuer effects. Controls instrument themselves in
/// their equation's units. No common intercept or time effects are added.
/// The initial weight uses independent issuer blocks with differenced noise
/// covariance DD' and identity for levels (GI). Efficient weighting, robust
/// covariance and the Hansen test use joint issuer moments across both blocks.
/// AR tests use only differenced residuals and never bridge calendar gaps.
///
/// # Arguments
///
/// * `spec` - [`crate::SystemGmmSpec`] combines [`crate::DynamicPanelSpec`]
///   level observations and inclusive instrument lags with equation and
///   covariance choices. Enable `system` only if the level moment restrictions
///   hold. Choose pooled or date-specific columns with `collapse`, then
///   optionally reduce lag columns with `components`. Keep the total instrument
///   count below the contributing issuer count. Enable `windmeijer` only with
///   `panel.two_step`.
///
/// # Returns
///
/// The common slope fit, original instrument descriptions and any reduction
/// loadings. With `system` enabled, one level residual accompanies each
/// differenced residual in `estimate.rows` order. Otherwise `level_residuals`
/// is empty. Check `estimate` for unavailable diagnostics.
///
/// # Errors
///
/// Rejects a correction without two-step weighting, too few contributing
/// issuers, duplicate or invalid observations, unsupported lags, unresolved
/// component boundaries, unidentified models and singular moment weights.
///
/// # References
///
/// - Blundell and Bond (1998). [Initial conditions and moment restrictions in
///   dynamic panel data models](https://doi.org/10.1016/S0304-4076(98)00009-8).
///   The additional level restrictions apply only when `system` is true.
///   Component reduction is optional here.
pub fn system_gmm(spec: &SystemGmmSpec) -> Result<SystemGmmFit> {
    fit(
        &spec.panel,
        spec.system,
        spec.collapse,
        spec.components,
        spec.windmeijer,
    )
}

pub(crate) fn fit(
    panel: &DynamicPanelSpec,
    system: bool,
    collapse: bool,
    components: Option<usize>,
    windmeijer: bool,
) -> Result<SystemGmmFit> {
    if windmeijer && !panel.two_step {
        return Err(invalid("Windmeijer correction requires two steps"));
    }
    let mut names = vec!["lag_y".into()];
    names.extend(panel.names.iter().cloned());
    check_names(&names, false)?;
    let (mut data, raw_instruments) = equations(panel, system, collapse, components)?;
    let mut instruments: Vec<_> = raw_instruments.iter().map(|i| i.name.clone()).collect();
    let loadings = if let Some(count) = components {
        let q = raw_instruments
            .iter()
            .take_while(|i| i.lag.is_some())
            .count();
        instruments.splice(0..q, (1..=count).map(|i| format!("pc_{i}")));
        Some(reduce(&mut data, &raw_instruments[..q], count)?)
    } else {
        None
    };
    let (estimate, level_residuals) =
        estimate(data, names, instruments, panel.two_step, windmeijer, None)?;
    Ok(SystemGmmFit {
        estimate,
        level_residuals,
        raw_instruments,
        loadings,
        windmeijer,
    })
}

#[derive(Default)]
struct DateBlock {
    depth: usize,
    diff: usize,
    level: usize,
}

fn lag_column(level: bool, period: Option<i32>, lag: usize) -> PanelInstrument {
    let source = if level { "difference_y" } else { "level_y" };
    let name = match period {
        Some(t) => format!("{source}_{lag}@{t}"),
        None => format!("{source}_{lag}"),
    };
    PanelInstrument {
        name,
        level,
        period,
        lag: Some(lag),
        support: 0,
    }
}

pub(crate) fn equations(
    s: &DynamicPanelSpec,
    system: bool,
    collapse: bool,
    components: Option<usize>,
) -> Result<(Equations, Vec<PanelInstrument>)> {
    let n = s.y.len();
    let k = s.names.len();
    if n != s.entities.len()
        || n.checked_mul(k) != Some(s.x.len())
        || s.min_lag < 2
        || s.min_lag > s.max_lag
        || s.max_lag >= n
        || s.x.iter().chain(&s.y).any(|v| !v.is_finite())
    {
        return Err(invalid(
            "expected aligned finite levels and 2 <= min_lag <= max_lag < rows",
        ));
    }
    check_workspace(n.saturating_mul(24).saturating_mul(k.saturating_add(1)))?;
    let order = sorted_rows(&s.entities, &s.periods)?;
    let mut runs = Vec::new();
    let mut dates = BTreeMap::<Option<i32>, DateBlock>::new();
    let mut history = 0;
    for (i, &r) in order.iter().enumerate() {
        if i > 0
            && s.entities[r] == s.entities[order[i - 1]]
            && s.periods[r].checked_sub(s.periods[order[i - 1]]) == Some(1)
        {
            history += 1;
        } else {
            history = 0;
        }
        if history >= s.min_lag {
            let key = (!collapse).then_some(s.periods[r]);
            let date = dates.entry(key).or_default();
            let depth = history.min(s.max_lag);
            date.depth = date.depth.max(depth);
            runs.push((i, depth, key));
        }
    }
    if !dates.values().any(|d| d.depth == s.max_lag) {
        return Err(invalid(
            "requested instrument lag has no consecutive history",
        ));
    }
    let blocks = 1 + usize::from(system);
    let rows: Vec<_> = runs.iter().map(|&(i, _, _)| order[i]).collect();
    let mut groups = Vec::new();
    let mut start = 0;
    for chunk in rows.chunk_by(|&a, &b| s.entities[a] == s.entities[b]) {
        let end = start + blocks * chunk.len();
        groups.push(start..end);
        start = end;
    }
    let m = rows.len() * blocks;
    let lags = dates.values().fold(0usize, |n, d| {
        n.saturating_add(d.depth - s.min_lag + blocks)
    });
    let retained = components.unwrap_or(lags);
    if retained == 0 || retained > lags || groups.len() <= retained.saturating_add(k * blocks) {
        return Err(invalid(
            "need a positive supported lag count and more retained issuers than instruments",
        ));
    }
    let q = lags.saturating_add(k * blocks);
    check_workspace(m.saturating_mul(24).saturating_mul(q.saturating_add(1)))?;
    check_work(
        m.saturating_mul(q).saturating_mul(q.min(m)),
        "dynamic panel instruments",
    )?;
    let mut raw = Vec::with_capacity(q);
    for (&key, date) in &mut dates {
        date.diff = raw.len();
        for h in s.min_lag..=date.depth {
            raw.push(lag_column(false, key, h));
        }
    }
    if system {
        for (&key, date) in &mut dates {
            date.level = raw.len();
            raw.push(lag_column(true, key, 1));
        }
    }
    for b in 0..blocks {
        let source = match (system, b) {
            (false, _) => "difference",
            (true, 0) => "control_difference",
            (true, _) => "control_level",
        };
        raw.extend(s.names.iter().map(|name| PanelInstrument {
            name: format!("{source}_{name}"),
            level: b == 1,
            period: None,
            lag: None,
            support: rows.len(),
        }));
    }
    let mut y = DVector::zeros(m);
    let mut x = DMatrix::zeros(m, k + 1);
    let mut z = DMatrix::zeros(m, q);
    let mut periods = vec![0; m];
    for g in &groups {
        let len = g.len() / blocks;
        for j in 0..len {
            let (i, depth, key) = runs[g.start / blocks + j];
            let (t, p) = (order[i], order[i - 1]);
            let date = &dates[&key];
            let r = g.start + j;
            periods[r] = s.periods[t];
            y[r] = s.y[t] - s.y[p];
            x[(r, 0)] = s.y[p] - s.y[order[i - 2]];
            for h in s.min_lag..=depth {
                let col = date.diff + (h - s.min_lag);
                z[(r, col)] = s.y[order[i - h]];
                raw[col].support += 1;
            }
            if system {
                periods[r + len] = s.periods[t];
                y[r + len] = s.y[t];
                x[(r + len, 0)] = s.y[p];
                z[(r + len, date.level)] = x[(r, 0)];
                raw[date.level].support += 1;
            }
            for c in 0..k {
                let value = s.x[t * k + c];
                let dx = value - s.x[p * k + c];
                x[(r, c + 1)] = dx;
                z[(r, lags + c)] = dx;
                if system {
                    x[(r + len, c + 1)] = value;
                    z[(r + len, lags + k + c)] = value;
                }
            }
        }
    }
    let support = raw.iter().map(|i| i.support).collect();
    Ok((
        Equations {
            y,
            x,
            z,
            rows,
            groups,
            periods,
            support,
            system,
        },
        raw,
    ))
}

// Avoid subtracting sample means: structural zeros for missing instruments
// must stay zero. Normalize magnitudes before taking Euclidean norms.
fn reduce(
    data: &mut Equations,
    instruments: &[PanelInstrument],
    count: usize,
) -> Result<Vec<Vec<f64>>> {
    let lags = instruments.len();
    let mut z = data.z.columns(0, lags).into_owned();
    let mut inverse = Vec::with_capacity(lags);
    for mut col in z.column_iter_mut() {
        let max = col.amax();
        if max == 0.0 || !max.is_finite() {
            return Err(invalid("PCA needs nonzero finite lag instruments"));
        }
        col.unscale_mut(max);
        let norm = col.norm();
        col.unscale_mut(norm);
        let scale = (1. / norm) / max;
        if !scale.is_finite() {
            return Err(invalid("PCA loading scale is unrepresentable"));
        }
        inverse.push(scale);
    }
    let svd = BoundedSvd::compute(z.clone(), SvdOptions::thin())?;
    let policy = RankCutoff::MaxDimEps { factor: 8. };
    if count > svd.rank(policy) {
        return Err(invalid("PCA count exceeds resolved lag rank"));
    }
    let values = svd.singular_values();
    if count < values.len()
        && values[count - 1] - values[count] <= policy.threshold(z.nrows(), lags, values[0])
    {
        return Err(invalid("PCA cutoff splits a tied singular subspace"));
    }
    let mut projection = svd
        .v_t()
        .ok_or_else(|| Error::Computation("missing PCA directions".into()))?
        .rows(0, count)
        .transpose();
    for mut col in projection.column_iter_mut() {
        if col[col.iamax()] < 0. {
            col.scale_mut(-1.);
        }
    }
    let scores = z * &projection;
    let controls = data.z.ncols() - lags;
    let mut reduced = DMatrix::zeros(data.z.nrows(), count + controls);
    reduced.columns_mut(0, count).copy_from(&scores);
    reduced
        .columns_mut(count, controls)
        .copy_from(&data.z.columns(lags, controls));
    data.z = reduced;
    // Lags in an equation-date block have nested support in ascending
    // lag order. The first resolved loading covers their union. Different
    // dates and different equations have disjoint sets of rows.
    let cutoff = policy.threshold(data.z.nrows(), lags, 1.);
    let support = projection.column_iter().map(|col| {
        let mut previous = None;
        let mut rows = 0;
        for (source, weight) in instruments.iter().zip(col.iter()) {
            let block = (source.level, source.period);
            if weight.abs() > cutoff && previous != Some(block) {
                rows += source.support;
                previous = Some(block);
            }
        }
        rows
    });
    data.support.splice(0..lags, support);
    for (i, scale) in inverse.into_iter().enumerate() {
        projection.row_mut(i).scale_mut(scale);
    }
    Ok(rows_of(&projection))
}
