//! Cross-sectional dependence in retained fixed-effect residuals.
//!
//! Pairwise overlap can vary on an unbalanced panel. Preserve unusable pairs
//! and separate descriptive summaries from the stricter support checks for the
//! normal reference distribution.

use crate::{FeFit, LinearDesign, check_workspace, panel};
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::norm_cdf, stats::correlation, summation::NeumaierAccumulator},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeMap};

/// Residual correlation for two distinct entities over exactly shared periods.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelPair {
    /// Smaller entity code in this unordered pair.
    pub left: i32,
    /// Larger entity code in this unordered pair.
    pub right: i32,
    /// Number of retained periods observed for both entities.
    pub overlap: usize,
    /// Pearson correlation centred on shared dates, absent when `reason` is set.
    pub correlation: Option<f64>,
    /// `insufficient_overlap` for fewer than two dates or `constant_residuals` for
    /// zero variation, including residuals indistinguishable from numerical noise.
    /// Absent when the shared dates support a correlation.
    pub reason: Option<String>,
}

/// Descriptive residual correlations and Pesaran's cross-sectional dependence test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelDependence {
    /// Number of entities after singleton removal.
    pub entities: usize,
    /// Number of distinct entity pairs with defined residual correlation.
    pub valid_pairs: usize,
    /// Number of distinct entity pairs with insufficient overlap or no residual variation.
    pub excluded_pairs: usize,
    /// All unordered pairs, sorted by left then right entity code.
    pub pairs: Vec<PanelPair>,
    /// Unweighted mean over valid pairs, absent when no correlations are defined.
    pub mean_correlation: Option<f64>,
    /// Unweighted mean absolute correlation, absent when `valid_pairs` is zero.
    pub mean_absolute_correlation: Option<f64>,
    /// Signed CD statistic, available only for full pair support without date absorption.
    pub cd: Option<f64>,
    /// Two-sided normal probability under independence, absent whenever `cd` is absent.
    pub p_value: Option<f64>,
    /// Why inference is absent, one of `too_few_entities`, `time_effects` or `undefined_pairs`.
    pub reason: Option<String>,
}

struct Observation {
    entity: i32,
    period: i32,
    residual: f64,
    tolerance: f64,
}

fn observations(fit: &FeFit) -> Result<Vec<Observation>> {
    let model = &fit.fit;
    crate::regression::report::check_terms(model)?;
    let sample = &fit.panel;
    let excluded = &sample.singleton_rows;
    let total = model.n_obs.saturating_add(excluded.len());
    let valid_effects = if sample.time_effects {
        // Each surviving two-way component spans at least two units and two dates.
        sample.components > 0
            && sample.components <= sample.entities.min(sample.periods) / 2
            && sample
                .entities
                .checked_add(sample.periods)
                .and_then(|n| n.checked_sub(sample.components))
                == Some(sample.absorbed_rank)
    } else {
        sample.components == sample.entities && sample.absorbed_rank == sample.entities
    };
    if model.design != LinearDesign::Absorbed
        || !valid_effects
        || sample.absorbed_rank.checked_add(model.names.len()) != Some(model.rank)
        || model.rows != sample.rows
        || model.n_obs != sample.rows.len()
        || fit.entities.len() != model.n_obs
        || fit.periods.len() != model.n_obs
        || fit.residual_tolerances.len() != model.n_obs
        || fit
            .residual_tolerances
            .iter()
            .any(|t| !t.is_finite() || *t < 0.0)
        || model.residuals.len() != model.n_obs
        || model.residuals.iter().any(|r| !r.is_finite())
        || sample.rows.windows(2).any(|w| w[0] >= w[1])
        || sample.rows.last().is_none_or(|&i| i >= total)
        || excluded.windows(2).any(|w| w[0] >= w[1])
        || excluded
            .iter()
            .any(|&i| i >= total || sample.rows.binary_search(&i).is_ok())
    {
        return Err(Error::Validation(
            "panel dependence requires aligned retained rows, entity and period keys, finite residuals and tolerances".into(),
        ));
    }

    check_workspace(model.n_obs.saturating_mul(12))?;
    let sorted = panel::sorted_rows(&fit.entities, &fit.periods)?;
    let mut rows = Vec::with_capacity(model.n_obs);
    let mut periods = BTreeMap::new();
    for i in sorted {
        *periods.entry(fit.periods[i]).or_insert(0usize) += 1;
        rows.push(Observation {
            entity: fit.entities[i],
            period: fit.periods[i],
            residual: model.residuals[i],
            tolerance: fit.residual_tolerances[i],
        });
    }
    if periods.len() != sample.periods
        || (sample.time_effects && periods.values().any(|&count| count < 2))
    {
        return Err(Error::Validation(
            "panel period support differs from the fitted sample".into(),
        ));
    }
    Ok(rows)
}

// The shared residuals are indistinguishable from a constant if their
// roundoff intervals have a common point, including a nonzero offset.
fn intersect(range: &mut (f64, f64), row: &Observation) {
    range.0 = range.0.max(row.residual - row.tolerance);
    range.1 = range.1.min(row.residual + row.tolerance);
}

fn pair(
    left: &[Observation],
    right: &[Observation],
    x: &mut Vec<f64>,
    y: &mut Vec<f64>,
) -> Result<PanelPair> {
    x.clear();
    y.clear();
    let (mut i, mut j) = (0, 0);
    let mut a = (f64::NEG_INFINITY, f64::INFINITY);
    let mut b = a;
    while i < left.len() && j < right.len() {
        match left[i].period.cmp(&right[j].period) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                intersect(&mut a, &left[i]);
                intersect(&mut b, &right[j]);
                x.push(left[i].residual);
                y.push(right[j].residual);
                i += 1;
                j += 1;
            }
        }
    }
    let rho = if a.0 > a.1 && b.0 > b.1 {
        correlation(x, y)?
    } else {
        None
    };
    let reason = if x.len() < 2 {
        Some("insufficient_overlap".into())
    } else if rho.is_none() {
        Some("constant_residuals".into())
    } else {
        None
    };
    Ok(PanelPair {
        left: left[0].entity,
        right: right[0].entity,
        overlap: x.len(),
        correlation: rho,
        reason,
    })
}

/// Measure cross-sectional dependence in a fixed-effects regression.
///
/// Each pair uses only exact common dates, with means calculated on that
/// overlap. CD sums the correlations weighted by the square root of their overlap
/// and divides by the square root of the number of pairs. Report descriptive
/// means alone when a pair is undefined or date effects were absorbed.
/// With date effects, [estimation-induced dependence](https://arxiv.org/abs/1810.03715)
/// can invalidate the usual normal reference law.
///
/// # Arguments
///
/// * `fit` - [`crate::FeFit`] returned by [`crate::fixed_effects()`]. Keep the
///   residuals, entity codes, period codes and outcome-unit tolerances aligned
///   with `panel.rows` after singleton pruning. A pair contributes only when
///   both series vary beyond those tolerances on at least two exact common
///   dates. Date absorption permits descriptive correlations only.
///
/// # Returns
///
/// One entry for every unordered retained entity pair, including excluded
/// pairs with their reasons. Means require at least one valid pair. Only a
/// complete pair table with at least two entities and no date effects yields
/// `cd` and `p_value`. Otherwise `reason` explains why inference is absent.
///
/// # Errors
///
/// Rejects inconsistent coefficient tests, duplicate keys, misaligned retained rows
/// or panel dimensions, nonfinite residuals and pair tables exceeding the workspace limit.
/// Reports computation errors if a correlation cannot be represented.
///
/// # References
///
/// - Pesaran (2004). [General Diagnostic Tests for Cross Section Dependence in
///   Panels](https://docs.iza.org/dp1240.pdf). Section 9 gives the
///   unbalanced-panel statistic.
pub fn panel_dependence(fit: &FeFit) -> Result<PanelDependence> {
    let rows = observations(fit)?;
    let groups: Vec<_> = rows.chunk_by(|a, b| a.entity == b.entity).collect();
    let entities = groups.len();
    if entities != fit.panel.entities || groups.iter().any(|group| group.len() < 2) {
        return Err(Error::Validation(
            "panel entity count differs from the fitted sample".into(),
        ));
    }
    let count = entities.saturating_mul(entities - 1) / 2;
    // Include the two scratch columns, sorted observations, group views,
    // pair records and the maximum per-pair exclusion string allocation.
    let words = (size_of::<PanelPair>() + 24).div_ceil(size_of::<f64>());
    check_workspace(
        count
            .saturating_mul(words)
            .saturating_add(rows.len().saturating_mul(12)),
    )?;
    let mut pairs = Vec::with_capacity(count);
    let (mut x, mut y) = (Vec::new(), Vec::new());
    let mut sum = NeumaierAccumulator::new();
    let mut absolute = NeumaierAccumulator::new();
    let mut weighted = NeumaierAccumulator::new();
    let mut valid_pairs = 0;
    for (i, left) in groups.iter().enumerate() {
        for right in &groups[i + 1..] {
            let result = pair(left, right, &mut x, &mut y)?;
            if let Some(rho) = result.correlation {
                valid_pairs += 1;
                sum.add(rho)?;
                absolute.add(rho.abs())?;
                weighted.add((result.overlap as f64).sqrt() * rho)?;
            }
            pairs.push(result);
        }
    }
    let excluded_pairs = count - valid_pairs;
    let reason = if entities < 2 {
        Some("too_few_entities".into())
    } else if fit.panel.time_effects {
        Some("time_effects".into())
    } else if excluded_pairs > 0 {
        Some("undefined_pairs".into())
    } else {
        None
    };
    let cd = if reason.is_none() {
        Some(weighted.get_total()? / (count as f64).sqrt())
    } else {
        None
    };
    let p_value = cd.map(|z| norm_cdf(-z.abs())).transpose()?.map(|p| 2.0 * p);
    let mean = |sum: NeumaierAccumulator| -> Result<Option<f64>> {
        let total = sum.get_total()?;
        Ok((valid_pairs > 0).then(|| total / valid_pairs as f64))
    };
    Ok(PanelDependence {
        entities,
        valid_pairs,
        excluded_pairs,
        pairs,
        mean_correlation: mean(sum)?,
        mean_absolute_correlation: mean(absolute)?,
        cd,
        p_value,
        reason,
    })
}
