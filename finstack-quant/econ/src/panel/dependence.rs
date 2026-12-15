//! Cross-sectional dependence in retained fixed-effect residuals.

use crate::{FeFit, LinearDesign, PanelIndex, check_workspace, panel};
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::norm_cdf, stats::correlation, summation::NeumaierAccumulator},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeSet};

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
    /// Pearson correlation after centring each residual series on the shared dates.
    pub correlation: Option<f64>,
    /// `insufficient_overlap` for fewer than two dates or `constant_residuals` for
    /// zero variation, including residuals indistinguishable from numerical noise.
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
    /// Unweighted mean absolute correlation over the same valid pairs.
    pub mean_absolute_correlation: Option<f64>,
    /// Signed CD statistic, available only for full pair support without date absorption.
    pub cd: Option<f64>,
    /// Two-sided asymptotic standard normal probability for the null of independence.
    pub p_value: Option<f64>,
    /// Why inference is absent, one of `too_few_entities`, `time_effects` or `undefined_pairs`.
    pub reason: Option<String>,
}

struct Observation {
    entity: i32,
    period: i32,
    residual: f64,
}

fn observations(fit: &FeFit, index: &PanelIndex) -> Result<Vec<Observation>> {
    let model = &fit.fit;
    let sample = &fit.panel;
    let total = index.entities.len();
    let excluded = &sample.singleton_rows;
    if model.design != LinearDesign::Absorbed
        || sample.time_effects != index.time_effects
        || model.rows != sample.rows
        || model.n_obs != sample.rows.len()
        || model.residuals.len() != model.n_obs
        || model.residuals.iter().any(|r| !r.is_finite())
        || model.n_obs.checked_add(excluded.len()) != Some(total)
        || excluded.windows(2).any(|w| w[0] >= w[1])
        || excluded
            .iter()
            .any(|&i| i >= total || sample.rows.binary_search(&i).is_ok())
        || panel::retained_rows(index)? != sample.rows
    {
        return Err(Error::Validation(
            "panel dependence requires the original panel and aligned finite fixed-effect residuals".into(),
        ));
    }

    let mut rows = Vec::with_capacity(model.n_obs);
    let mut periods = BTreeSet::new();
    for (&i, &residual) in sample.rows.iter().zip(&model.residuals) {
        periods.insert(index.periods[i]);
        rows.push(Observation {
            entity: index.entities[i],
            period: index.periods[i],
            // The original estimator knows the scale of the transformed outcome.
            // A correlation of its roundoff errors has no statistical meaning.
            residual: if model.negligible_residuals {
                0.0
            } else {
                residual
            },
        });
    }
    if periods.len() != sample.periods {
        return Err(Error::Validation(
            "panel period count differs from the fitted sample".into(),
        ));
    }
    rows.sort_unstable_by_key(|row| (row.entity, row.period));
    Ok(rows)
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
    while i < left.len() && j < right.len() {
        match left[i].period.cmp(&right[j].period) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                x.push(left[i].residual);
                y.push(right[j].residual);
                i += 1;
                j += 1;
            }
        }
    }
    let rho = correlation(x, y)?;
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
/// overlap. Following [Pesaran, section 9](https://docs.iza.org/dp1240.pdf),
/// CD sums the correlations weighted by the square root of their overlap
/// and divides by the square root of the number of pairs. Report descriptive
/// means alone when a pair is undefined or date effects were absorbed.
/// With date effects, [estimation-induced dependence](https://arxiv.org/abs/1810.03715)
/// can invalidate the usual normal reference law.
///
/// # Arguments
///
/// * `fit` - Result of [`crate::fixed_effects`]. Residuals correspond to its
///   retained rows after recursive singleton removal.
/// * `panel` - Original entity and period identifiers in the estimation input
///   order, including excluded rows and the original date-effects choice.
///   Always supply the original keys. Changes preserving row counts and
///   singleton membership cannot in general be detected from the stored fit.
///
/// # Errors
///
/// Rejects duplicate keys, inconsistent retained rows or panel dimensions,
/// nonfinite residuals and pair tables exceeding the workspace limit.
/// Reports computation errors if a correlation cannot be represented.
pub fn panel_dependence(fit: &FeFit, panel: &PanelIndex) -> Result<PanelDependence> {
    let rows = observations(fit, panel)?;
    let groups: Vec<_> = rows.chunk_by(|a, b| a.entity == b.entity).collect();
    let entities = groups.len();
    if entities == 0 || entities != fit.panel.entities {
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
    } else if panel.time_effects {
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
