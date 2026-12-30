//! Publication-aware pairwise bridges and grouped news on the same monthly grid.
//!
//! The target and each predictor share a month grid but have independent
//! release histories. Interpolation can use both visible endpoints. Rebuild
//! the vintage for each decision instead of trimming an already filled grid.
use crate::{
    FactorAggregation, FactorRelease, FactorSeries, NewsFit, NewsSpec, check_names,
    check_workspace, checks::ensure_finite_computation, factors::Vintage, news,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{LeastSquares, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Joint vintage for independent quarterly regressions on monthly indicators.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VintageBridgeSpec {
    /// Quarterly target first, then one or more monthly indicators.
    pub series: Vec<FactorSeries>,
    /// Unsorted original observations and revisions with publication days.
    pub releases: Vec<FactorRelease>,
    /// First included monthly ordinal, with month zero the first month of a quarter.
    pub first_month: i32,
    /// Closing month of the unpublished quarter, congruent to two modulo three.
    pub month: i32,
    /// Inclusive publication cutoff in days since 1970-01-01.
    pub cutoff: i32,
    /// One nonnegative month lag from quarter close per indicator, in series order.
    pub lags: Vec<usize>,
    /// Linearly interpolate internal indicator gaps between visible observations.
    pub interpolate: bool,
    /// Maximum number of trailing months filled from the final visible indicator.
    pub carry: usize,
    /// Nonnegative raw sum-of-squares penalty per squared slope, intercept exempt.
    pub ridge: f64,
    /// Required matched historical quarters per indicator, at least three.
    pub min_history: usize,
}

/// Auditable imputation decisions and fit for one pairwise regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PairwiseBridge {
    /// Monthly indicator label in the supplied series order.
    pub indicator: String,
    /// Lag from quarter close in months.
    pub lag: usize,
    /// Monthly values on the full grid, null where the vintage gives no support.
    pub values: Vec<Option<f64>>,
    /// Monthly ordinals interpolated within this vintage.
    pub interpolated: Vec<i32>,
    /// Monthly ordinals copied after the last release.
    pub carried: Vec<i32>,
    /// Closing months of the fitted historical quarters.
    pub training: Vec<i32>,
    /// Intercept and slope in the original series units when estimable.
    pub coefficients: Option<[f64; 2]>,
    /// Conditional quarterly estimate, absent for excluded equations.
    pub estimate: Option<f64>,
    /// Reason an equation was excluded from the median, absent for an eligible estimate.
    pub exclusion: Option<String>,
}

/// Median bridge forecast with its exact information set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VintageBridgeFit {
    /// Target label followed by the monthly indicator labels in request order.
    pub names: Vec<String>,
    /// First reference month represented in the source grid.
    pub first_month: i32,
    /// Closing month ordinal of the pending target quarter.
    pub month: i32,
    /// Inclusive publication cutoff in days since 1970-01-01.
    pub cutoff: i32,
    /// Original source IDs by month then column, null for missing or imputed cells.
    pub source_ids: Vec<Option<String>>,
    /// Raw sum of squares penalty applied to each slope.
    pub ridge: f64,
    /// Individual equations in indicator order, including failures.
    pub equations: Vec<PairwiseBridge>,
    /// Median in quarterly target units, absent if every equation was excluded.
    pub value: Option<f64>,
}

fn fit_pair(
    s: &VintageBridgeSpec,
    v: &Vintage<'_>,
    col: usize,
    lag: usize,
) -> Result<PairwiseBridge> {
    let mut fit = PairwiseBridge {
        indicator: v.names[col].clone(),
        lag,
        values: v
            .cells
            .chunks_exact(v.width)
            .map(|row| row[col].map(|r| r.value))
            .collect(),
        interpolated: vec![],
        carried: vec![],
        training: vec![],
        coefficients: None,
        estimate: None,
        exclusion: None,
    };
    let month = |t: usize| s.first_month + t as i32;
    let mut prior = None;
    for t in 0..v.months {
        let Some(y) = fit.values[t] else { continue };
        if s.interpolate
            && let Some((left, x)) = prior
        {
            for j in left + 1..t {
                let w = (j - left) as f64 / (t - left) as f64;
                fit.values[j] = Some(ensure_finite_computation(
                    (1. - w) * x + w * y,
                    "Bridge interpolation overflow",
                )?);
                fit.interpolated.push(month(j));
            }
        }
        prior = Some((t, y));
    }
    if let Some((left, x)) = prior {
        for j in left + 1..=left.saturating_add(s.carry).min(v.months - 1) {
            fit.values[j] = Some(x);
            fit.carried.push(month(j));
        }
    }
    let mut design = vec![];
    let mut labels = vec![];
    for t in lag..v.months - 1 {
        if let (Some(y), Some(x)) = (v.cells[t * v.width], fit.values[t - lag]) {
            fit.training.push(month(t));
            design.extend([1., x]);
            labels.push(y.value);
        }
    }
    if let Some(x) = fit.values[v.months - 1 - lag] {
        if labels.len() < s.min_history {
            fit.exclusion = Some("Too few matched quarters".into());
        } else {
            // One synthetic row penalizes the slope only, including for nonzero-mean designs.
            if s.ridge > 0. {
                design.extend([0., s.ridge.sqrt()]);
                labels.push(0.);
            }
            match LeastSquares::fit(&design, 2, &labels, false, None) {
                Ok(solution) => {
                    let b = solution.coefficients();
                    fit.coefficients = Some([b[0], b[1]]);
                    fit.estimate = Some(ensure_finite_computation(
                        b[0] + b[1] * x,
                        "Bridge forecast overflow",
                    )?);
                }
                Err(error) => fit.exclusion = Some(error.to_string()),
            }
        }
    } else {
        fit.exclusion = Some("Lagged indicator unavailable at cutoff".into());
    }
    Ok(fit)
}

/// Estimate a quarterly target by the median of eligible lagged indicator regressions.
///
/// Each equation uses one lagged monthly cell at each quarter close. An
/// interpolated cell can depend on a later month within this vintage.
/// Repeat the selection at each historical cutoff for a real-time study.
/// For bridges that match month positions in historical releases, see
/// [`crate::nowcast()`].
///
/// # Arguments
///
/// * `spec` - [`crate::VintageBridgeSpec`] lists the unpublished quarterly target first
///   and monthly indicators thereafter. Set the target month to a quarter close and
///   supply one nonnegative monthly lag per indicator. The inclusive publication cutoff
///   applies before optional gap filling. Require at least three matched quarters per
///   equation. The same nonnegative ridge penalty applies to each unscaled slope and
///   leaves its intercept unpenalized.
///
/// # Returns
///
/// One equation per indicator, including imputation dates and matched
/// quarters. Unsupported regressions carry an `exclusion` reason. The median
/// is absent when no equation is eligible. The source grid preserves publication
/// IDs only for observations visible before filling gaps.
///
/// # Errors
///
/// Rejects ambiguous publications, a released target, invalid date or frequency
/// assignments, infeasible lags, invalid fitting controls and excessive storage.
///
/// # References
///
/// Angelini et al. (2008), [Short-term forecasts of euro area GDP growth](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf),
/// section 2, describe quarterly bridge regressions. Here the indicators
/// enter separate equations with a single monthly lag, followed by median pooling.
///
/// # Examples
///
/// The indicator arrives after the decision day. Its unavailable equation
/// remains in the report, with no fabricated quarterly estimate.
///
/// ```
/// use finstack_quant_econ::{FactorAggregation, FactorRelease, FactorSeries,
///     VintageBridgeSpec, vintage_bridge};
///
/// let fit = vintage_bridge(&VintageBridgeSpec {
///     series: vec![
///         FactorSeries { name: "output".into(), aggregation: FactorAggregation::Sum },
///         FactorSeries { name: "orders".into(), aggregation: FactorAggregation::Monthly },
///     ],
///     releases: vec![FactorRelease {
///         id: "late".into(), name: "orders".into(), month: 11, available: 401, value: 7.,
///     }],
///     first_month: 0, month: 11, cutoff: 400, lags: vec![0],
///     interpolate: false, carry: 0, ridge: 0., min_history: 3,
/// })?;
/// assert!(fit.value.is_none());
/// assert!(fit.equations[0].exclusion.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn vintage_bridge(spec: &VintageBridgeSpec) -> Result<VintageBridgeFit> {
    if spec.series.len() < 2
        || spec.series[0].aggregation == FactorAggregation::Monthly
        || spec.series[1..]
            .iter()
            .any(|s| s.aggregation != FactorAggregation::Monthly)
        || spec.month.rem_euclid(3) != 2
        || spec.lags.len() != spec.series.len() - 1
        || spec.min_history < 3
        || !spec.ridge.is_finite()
        || spec.ridge < 0.
    {
        return Err(Error::Validation("Bridge requires one quarterly target at quarter close, monthly indicators with lags, at least three training quarters and finite nonnegative ridge".into()));
    }
    let n = usize::try_from(i64::from(spec.month) - i64::from(spec.first_month) + 1).unwrap_or(0);
    if spec.lags.iter().any(|&lag| lag >= n) {
        return Err(Error::Validation("Bridge lag outside monthly grid".into()));
    }
    let bytes = spec
        .releases
        .iter()
        .fold(0usize, |n, r| n.saturating_add(r.id.len()));
    check_workspace(
        n.saturating_mul(spec.series.len())
            .saturating_mul(40)
            .saturating_add(bytes.div_ceil(8))
            .saturating_add(spec.releases.len().saturating_mul(24)),
    )?;
    let v = Vintage::select(
        &spec.series,
        &spec.releases,
        spec.first_month,
        spec.month,
        spec.cutoff,
    )?;
    if v.cells[(n - 1) * v.width].is_some() {
        return Err(Error::Validation(
            "Bridge target has already been published".into(),
        ));
    }
    let equations = spec
        .lags
        .iter()
        .enumerate()
        .map(|(i, &lag)| fit_pair(spec, &v, i + 1, lag))
        .collect::<Result<Vec<_>>>()?;
    let estimates: Vec<_> = equations.iter().filter_map(|f| f.estimate).collect();
    let value = if estimates.is_empty() {
        None
    } else {
        median(&estimates)?
    };
    Ok(VintageBridgeFit {
        names: v.names,
        first_month: spec.first_month,
        month: spec.month,
        cutoff: spec.cutoff,
        source_ids: v.cells.iter().map(|r| r.map(|x| x.id.clone())).collect(),
        ridge: spec.ridge,
        equations,
        value,
    })
}

/// Group labels for simultaneous news and historical revisions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupedNewsSpec {
    /// Identical target and archive at two ordered cutoffs.
    pub vintages: NewsSpec,
    /// One nonblank group per model series, repeated labels combine contributions.
    pub groups: Vec<String>,
}

/// Frozen-parameter effects of the changed publications in one group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsGroup {
    /// Group label shared by all included series, matched exactly.
    pub name: String,
    /// Included publication IDs in contribution order.
    pub ids: Vec<String>,
    /// Combined impact of corrections to previously visible cells.
    pub revision: f64,
    /// Combined impact of newly visible cells.
    pub news: f64,
}

/// Reconciled attribution in target units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupedNewsFit {
    /// Frozen-parameter effects and separate model refit.
    pub update: NewsFit,
    /// Group effects in first occurrence order, including unchanged groups.
    pub groups: Vec<NewsGroup>,
    /// Current estimate minus the earlier estimate.
    pub change: f64,
    /// Change less the sum of all groups and the refit, in target units.
    pub residual: f64,
}

/// Reconcile grouped revisions and joint news against the full nowcast change.
///
/// # Arguments
///
/// * `spec` - [`crate::GroupedNewsSpec`] pairs a two-cutoff news request with one
///   nonblank group label per model series in declared order, including the target.
///   Reuse a label to pool impacts. Include unchanged series so group membership does
///   not depend on the realized release pattern.
///
/// # Returns
///
/// The ungrouped [`crate::news()`] update and group totals in order of
/// first label occurrence, including groups with no changed publications.
/// The refit stays outside the groups. `residual` measures reconciliation
/// error in target units.
///
/// # Errors
///
/// Rejects missing labels, invalid vintages, unsuccessful fits or failure to
/// reconcile the groups and refit to the total change within numerical precision.
///
/// # References
///
/// Giannone, Reichlin and Small (2008), [Nowcasting: The real-time informational
/// content of macroeconomic data](https://doi.org/10.1016/j.jmoneco.2008.05.010),
/// motivate separating news from a prior expectation. Grouping the joint
/// impacts by label leaves the aggregate refit unchanged.
pub fn grouped_news(spec: &GroupedNewsSpec) -> Result<GroupedNewsFit> {
    let model = &spec.vintages.nowcast.model;
    if spec.groups.len() != model.series.len() {
        return Err(Error::Validation("One group per series is required".into()));
    }
    check_workspace(
        model
            .releases
            .len()
            .saturating_mul(32)
            .saturating_add(spec.groups.len().saturating_mul(32)),
    )?;
    let mut names = vec![];
    let mut seen = BTreeSet::new();
    let mut series = BTreeMap::new();
    for (s, label) in model.series.iter().zip(&spec.groups) {
        if seen.insert(label) {
            names.push(label.clone());
        }
        series.insert(&s.name, label);
    }
    check_names(&names, false)?;
    let update = news(&spec.vintages)?;
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let labels: BTreeMap<_, _> = model
        .releases
        .iter()
        .map(|r| (&r.id, series[&r.name]))
        .collect();
    for c in &update.contributions {
        groups.entry(labels[&c.id]).or_default().push(c);
    }
    let groups = names
        .into_iter()
        .map(|name| {
            let rows = groups.remove(&name).unwrap_or_default();
            let total = |old| {
                neumaier_sum(
                    rows.iter()
                        .filter(|c| c.previous_id.is_some() == old)
                        .map(|c| c.impact),
                )
            };
            Ok(NewsGroup {
                name,
                ids: rows.iter().map(|c| c.id.clone()).collect(),
                revision: total(true)?,
                news: total(false)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let change = ensure_finite_computation(update.current - update.prior, "News change overflow")?;
    let total = neumaier_sum(
        groups
            .iter()
            .flat_map(|g| [g.revision, g.news])
            .chain([update.refit]),
    )?;
    let residual = change - total;
    if !residual.is_finite()
        || residual.abs()
            > 1e-8
                * update
                    .prior
                    .abs()
                    .max(update.current.abs())
                    .max(total.abs())
                    .max(1.)
    {
        return Err(Error::Computation(
            "Grouped news failed to reconcile".into(),
        ));
    }
    Ok(GroupedNewsFit {
        update,
        groups,
        change,
        residual,
    })
}
