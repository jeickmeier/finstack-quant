//! Transform complete level observations before fitting a static equation.
//!
//! Between regression collapses each entity to one mean. First differences use
//! consecutive pairs only. Random effects and Mundlak quasi-demean using
//! estimated variance components. Categorical absorption removes the joint
//! dummy space. Each transformation records its own mapping back to input
//! rows.

use super::{CategoricalAbsorption, absorption};
use crate::{
    Covariance, FeSpec, LinearFit, LinearSpec, PanelIndex, check_finite, check_level, check_names,
    check_work, check_workspace, ensure_finite_computation, fixed_effects, map_core_numeric,
    panel::sorted_rows, regression::linear, with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        stats::{LeastSquares, mean},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Complete observations for a static regression. Input order is arbitrary.
///
/// Use one row per observed entity–period key. Provide levels even for first
/// differences and keep outcome and predictor units consistent across
/// entities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticPanelData {
    /// At least one nonblank predictor label, unique after trimming. Reserve
    /// `intercept` for the fitted constant.
    pub names: Vec<String>,
    /// Finite predictor rows, one entry per name, without an intercept.
    pub x: Vec<Vec<f64>>,
    /// Finite outcomes aligned with the predictor rows.
    pub y: Vec<f64>,
    /// Entity identifiers aligned with outcomes, representing at least two units.
    pub entities: Vec<i32>,
    /// Ordinal dates, unique within each entity. A unit step means consecutive dates.
    pub periods: Vec<i32>,
}

/// Transformation applied before ordinary least squares.
///
/// With G entities, K predictors and V predictors varying within at least one
/// entity, random and Mundlak fits need `G > K + 1` and more than `G + V` rows
/// for variance component estimation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StaticPanelMethod {
    /// Equally weighted entity means, including a constant.
    Between,
    /// Consecutive differences through the origin. Gaps break runs.
    FirstDifference,
    /// One-way Swamy–Arora feasible GLS, including a transformed constant.
    Random,
    /// Add the entity means of time-varying regressors to the random-effects design.
    Mundlak,
    /// Project off all specified categories jointly, including their common constant.
    Absorb,
}

/// Static estimator, sample and pointwise inference choices.
///
/// Provide at least one categorical axis for `Absorb` and leave `effects`
/// empty otherwise. Clustering uses the entity and optionally the date of
/// the last contributing source row. Between means exclude date clustering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticPanelSpec {
    /// Complete level observations and slope labels before any transformation.
    pub data: StaticPanelData,
    /// Regression transformation, including its intercept convention.
    pub method: StaticPanelMethod,
    /// Two-sided interval coverage, strictly between zero and one.
    pub level: f64,
    /// Classical by default, or entity or entity-period CR0 or CR1.
    /// Between regressions have no time dimension for clustering.
    #[serde(default)]
    pub covariance: Option<Covariance>,
    /// For absorption only, one aligned code vector per categorical dimension.
    /// Include entity and period codes explicitly if those effects are desired.
    #[serde(default)]
    pub effects: Vec<Vec<i32>>,
}

/// Unbalanced Swamy–Arora estimates using the weighted between projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwamyArora {
    /// Idiosyncratic variance in squared response units, using within residual degrees of freedom.
    pub within_variance: f64,
    /// Entity intercept variance in squared response units, floored at zero.
    pub entity_variance: f64,
    /// Whether the untruncated entity component was negative.
    pub truncated: bool,
    /// Distinct entity identifiers indexing the quasi-demeaning fractions in ascending order.
    pub entities: Vec<i32>,
    /// Fraction of each entity mean removed, in the order of the reported entities.
    pub theta: Vec<f64>,
}

/// Static regression results with source indices for each transformed row.
///
/// Use `source_rows` to recover both endpoints of each change or every
/// observation behind a group mean. For quasi-demeaning and absorption it
/// identifies the outcome row even though the transformation uses other rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticPanelFit {
    /// Transformation determining the support and scale of each fitted residual.
    pub method: StaticPanelMethod,
    /// Linear regression in transformed coordinates. For random and Mundlak
    /// effects the first explicit column is the quasi-demeaned constant.
    pub fit: LinearFit,
    /// Original zero-based rows per residual. Between means list entire groups,
    /// differences list earlier then later rows, other fits list the outcome row.
    pub source_rows: Vec<Vec<usize>>,
    /// Variance estimates for random and correlated random effects only.
    pub components: Option<SwamyArora>,
    /// Projection diagnostics for categorical absorption only.
    pub absorption: Option<CategoricalAbsorption>,
}

impl StaticPanelData {
    pub(super) fn groups(&self) -> Result<Vec<Vec<usize>>> {
        let n = self.y.len();
        let k = self.names.len();
        if k == 0
            || self.entities.len() != n
            || self.x.len() != n
            || self.x.iter().any(|r| r.len() != k)
        {
            return Err(Error::Validation(
                "static panel needs aligned data and one column per named slope".into(),
            ));
        }
        check_workspace(n.saturating_mul(k.saturating_add(6)).saturating_mul(8))?;
        check_work(
            n.saturating_mul(k).saturating_mul(k),
            "static panel regression",
        )?;
        check_names(&self.names, true)?;
        check_finite(self.y.iter().chain(self.x.iter().flatten()))?;
        let order = sorted_rows(&self.entities, &self.periods)?;
        let groups: Vec<_> = order
            .chunk_by(|&i, &j| self.entities[i] == self.entities[j])
            .map(<[usize]>::to_vec)
            .collect();
        if groups.len() < 2 {
            return Err(Error::Validation(
                "static panel needs at least two entities".into(),
            ));
        }
        Ok(groups)
    }

    pub(super) fn varying(&self, groups: &[Vec<usize>]) -> Vec<usize> {
        (0..self.names.len())
            .filter(|&j| {
                groups.iter().any(|g| {
                    g.iter()
                        .any(|&i| (self.x[i][j] - self.x[g[0]][j]).abs() > 0.0)
                })
            })
            .collect()
    }

    pub(super) fn within(&self, columns: &[usize]) -> Result<LinearFit> {
        let x: Vec<_> = self
            .x
            .iter()
            .flat_map(|row| columns.iter().map(|&j| row[j]))
            .collect();
        let spec = FeSpec {
            names: columns.iter().map(|&j| self.names[j].clone()).collect(),
            panel: PanelIndex {
                entities: self.entities.clone(),
                periods: self.periods.clone(),
                time_effects: false,
            },
            covariance: Covariance::Classical,
            level: 0.95,
        };
        Ok(fixed_effects(&x, &self.y, &spec)?.fit)
    }
}

pub(super) fn average(values: &[f64]) -> Result<f64> {
    mean(values)?.ok_or_else(|| Error::Validation("empty static panel group".into()))
}

#[derive(Default)]
pub(super) struct Transformed {
    pub(super) x: Vec<f64>,
    pub(super) y: Vec<f64>,
    pub(super) names: Vec<String>,
    pub(super) intercept: bool,
    pub(super) source_rows: Vec<Vec<usize>>,
    pub(super) components: Option<SwamyArora>,
    pub(super) absorption: Option<CategoricalAbsorption>,
}

impl Transformed {
    pub(super) fn fit(
        &self,
        data: &StaticPanelData,
        level: f64,
        covariance: Covariance,
    ) -> Result<LinearFit> {
        // The last source row dates each difference. Between has no date cluster.
        let rows: Vec<_> = self.source_rows.iter().map(|g| g[g.len() - 1]).collect();
        let spec = LinearSpec {
            names: self.names.clone(),
            intercept: self.intercept,
            covariance,
            level,
            weights: None,
            periods: None,
            clusters: covariance
                .clustered()
                .then(|| rows.iter().map(|&i| data.entities[i]).collect()),
            other_clusters: covariance
                .two_way()
                .then(|| rows.iter().map(|&i| data.periods[i]).collect()),
        };
        let rank = self.absorption.as_ref().map_or(0, |a| a.rank);
        linear::fit(&self.x, &self.y, &spec, rank, &rows)
    }
}

fn between(data: &StaticPanelData, groups: &[Vec<usize>]) -> Result<Transformed> {
    let mut out = Transformed {
        names: data.names.clone(),
        intercept: true,
        source_rows: groups.to_vec(),
        ..Default::default()
    };
    for group in groups {
        out.y.push(average(
            &group.iter().map(|&i| data.y[i]).collect::<Vec<_>>(),
        )?);
        for (j, _) in data.names.iter().enumerate() {
            out.x.push(average(
                &group.iter().map(|&i| data.x[i][j]).collect::<Vec<_>>(),
            )?);
        }
    }
    Ok(out)
}

pub(super) fn differences(data: &StaticPanelData, groups: &[Vec<usize>]) -> Transformed {
    let mut out = Transformed {
        names: data.names.clone(),
        ..Default::default()
    };
    for pair in groups.iter().flat_map(|g| g.windows(2)) {
        let (a, b) = (pair[0], pair[1]);
        if data.periods[a].checked_add(1) == Some(data.periods[b]) {
            out.source_rows.push(pair.to_vec());
            out.y.push(data.y[b] - data.y[a]);
            out.x.extend(
                data.x[b]
                    .iter()
                    .zip(&data.x[a])
                    .map(|(later, earlier)| later - earlier),
            );
        }
    }
    out
}

fn components(
    data: &StaticPanelData,
    groups: &[Vec<usize>],
    means: &Transformed,
    varying: &[usize],
) -> Result<SwamyArora> {
    let n = data.y.len();
    let k = data.names.len();
    let g = groups.len();
    if g <= k + 1 || n <= g + varying.len() {
        return Err(Error::Validation(
            "Swamy–Arora needs positive between and within residual degrees of freedom".into(),
        ));
    }
    let within_variance = if varying.is_empty() {
        let rss = neumaier_sum(groups.iter().zip(&means.y).flat_map(|(group, &m)| {
            group
                .iter()
                .map(move |&i| elementary::powi(data.y[i] - m, 2))
        }))?;
        rss / (n - g) as f64
    } else {
        let fit = data.within(varying)?;
        if fit.negligible_residuals {
            return Err(Error::Validation(
                "unresolved idiosyncratic variance".into(),
            ));
        }
        fit.rss / fit.residual_df as f64
    };
    if !(within_variance.is_finite() && within_variance > 0.0) {
        return Err(Error::Validation(
            "Swamy–Arora requires positive idiosyncratic variance".into(),
        ));
    }
    // Baltagi–Chang correction. The residual maker for the weighted
    // between regression gives trace(M_B diag(T_i)) without forming M_B.
    let counts: Vec<_> = groups.iter().map(|g| g.len() as f64).collect();
    let aux = LeastSquares::fit(&means.x, k, &means.y, true, Some(&counts))
        .map_err(|err| map_core_numeric("Swamy–Arora between regression", err))?;
    let weighted_rss = neumaier_sum(counts.iter().zip(aux.residuals()).map(|(t, e)| t * e * e))?;
    let trace = neumaier_sum(
        counts
            .iter()
            .zip(aux.leverage())
            .map(|(t, h)| t * (1.0 - h)),
    )?;
    if trace <= 0.0 {
        return Err(Error::Validation("unidentified entity variance".into()));
    }
    let raw = ensure_finite_computation(
        (weighted_rss - (g - k - 1) as f64 * within_variance) / trace,
        "entity variance overflow",
    )?;
    let entity_variance = raw.max(0.0);
    let theta = counts
        .iter()
        .map(|t| 1.0 - (within_variance / (within_variance + t * entity_variance)).sqrt())
        .collect::<Vec<_>>();
    if theta.iter().any(|&v| !(0.0..1.0).contains(&v)) {
        return Err(Error::Computation(
            "unresolved random-effects transformation".into(),
        ));
    }
    Ok(SwamyArora {
        within_variance,
        entity_variance,
        truncated: raw < 0.0,
        entities: groups.iter().map(|g| data.entities[g[0]]).collect(),
        theta,
    })
}

pub(super) fn random(
    data: &StaticPanelData,
    groups: &[Vec<usize>],
    mundlak: bool,
) -> Result<Transformed> {
    let varying = data.varying(groups);
    let means = between(data, groups)?;
    let components = components(data, groups, &means, &varying)?;
    let mut names = with_intercept_name(&data.names, true);
    if mundlak {
        names.extend(varying.iter().map(|&j| format!("mean({})", data.names[j])));
    }
    let mut out = Transformed {
        names,
        ..Default::default()
    };
    for (s, group) in groups.iter().enumerate() {
        let theta = components.theta[s];
        let start = s * data.names.len();
        let x_bar = &means.x[start..start + data.names.len()];
        for &i in group {
            out.source_rows.push(vec![i]);
            out.y.push(data.y[i] - theta * means.y[s]);
            out.x.push(1.0 - theta);
            out.x
                .extend(data.x[i].iter().zip(x_bar).map(|(x, m)| x - theta * m));
            if mundlak {
                out.x
                    .extend(varying.iter().map(|&j| (1.0 - theta) * x_bar[j]));
            }
        }
    }
    out.components = Some(components);
    Ok(out)
}

/// Estimate a static panel regression with classical or clustered inference.
///
/// The Swamy–Arora estimator uses within residual degrees of freedom and
/// the unbalanced weighted-between trace correction. Mundlak uses these
/// same components and appends means of time-varying slopes only.
///
/// # Arguments
///
/// * `spec` - [`crate::StaticPanelSpec`] pairs complete
///   [`crate::StaticPanelData`] for at least two entities with a transformation
///   and coverage probability in (0, 1). Supply levels without a constant. Only
///   absorption accepts and requires categorical code vectors. Omitting
///   covariance selects classical inference. Between means permit entity
///   clustering only, while other methods also support entity–date clustering.
///
/// # Returns
///
/// A regression in transformed coordinates and one source-index list per
/// residual. Random and Mundlak estimates include variance components.
/// Absorption instead reports singleton exclusions and dummy rank. Neither
/// diagnostic applies to means or differences.
///
/// # Errors
///
/// Rejects duplicate keys, insufficient support, singular designs, invalid
/// covariance choices or nonfinite data. Projection or numerical failures
/// return computation errors.
///
/// # References
///
/// - Swamy and Arora (1972). [The Exact Finite Sample Properties of the
///   Estimators of Coefficients in the Error Components Regression
///   Models](https://ideas.repec.org/a/ecm/emetrp/v40y1972i2p261-75.html). The
///   random-effects and Mundlak fits use an unbalanced-panel trace adjustment.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{StaticPanelData, StaticPanelMethod, StaticPanelSpec, static_panel};
///
/// let fit = static_panel(&StaticPanelSpec {
///     data: StaticPanelData {
///         names: vec!["sales".into()],
///         x: vec![vec![1.], vec![2.], vec![5.], vec![2.], vec![4.], vec![6.]],
///         y: vec![1., 3., 4., 2., 5., 9.],
///         entities: vec![1, 1, 1, 2, 2, 2],
///         periods: vec![1, 2, 4, 1, 2, 3],
///     },
///     method: StaticPanelMethod::FirstDifference,
///     level: 0.95, covariance: None, effects: vec![],
/// })?;
/// // The gap between periods 2 and 4 excludes the third input row.
/// assert_eq!(fit.source_rows, vec![vec![0, 1], vec![3, 4], vec![4, 5]]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn static_panel(spec: &StaticPanelSpec) -> Result<StaticPanelFit> {
    let data = &spec.data;
    check_level(spec.level)?;
    let groups = data.groups()?;
    let covariance = spec.covariance.unwrap_or(Covariance::Classical);
    if (covariance != Covariance::Classical && !covariance.clustered())
        || (covariance.two_way() && spec.method == StaticPanelMethod::Between)
    {
        return Err(Error::Validation(
            "unsupported covariance for static panel transformation".into(),
        ));
    }
    if (spec.method == StaticPanelMethod::Absorb) == spec.effects.is_empty() {
        return Err(Error::Validation(
            "only absorption requires categorical effect vectors".into(),
        ));
    }
    let transformed = match spec.method {
        StaticPanelMethod::Between => between(data, &groups)?,
        StaticPanelMethod::FirstDifference => differences(data, &groups),
        StaticPanelMethod::Random | StaticPanelMethod::Mundlak => {
            random(data, &groups, spec.method == StaticPanelMethod::Mundlak)?
        }
        StaticPanelMethod::Absorb => absorption::absorb(data, &spec.effects)?,
    };
    let fit = transformed.fit(data, spec.level, covariance)?;
    Ok(StaticPanelFit {
        method: spec.method,
        fit,
        source_rows: transformed.source_rows,
        components: transformed.components,
        absorption: transformed.absorption,
    })
}
