//! Conditional projection of a simultaneous release batch, at fixed parameters.
//!
//! A revision changes an existing cell. A new release expands the conditioned
//! set. Treating the second group jointly keeps correlated releases from being
//! credited according to their order in the input.

use super::{
    DynamicFactorSpec, FactorNowcastSpec, Vintage,
    em::{self, Estimated},
    invalid,
    model::quarterly_cells,
};
use crate::{KalmanFit, checks::map_core_numeric, kalman};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, scaled_dot},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Two publication vintages for a single, unchanged target and monthly grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsSpec {
    /// Target and estimation archive with the current inclusive cutoff.
    pub nowcast: FactorNowcastSpec,
    /// Strictly earlier cutoff in days since 1970-01-01, applied to the same archive.
    pub previous_cutoff: i32,
}

/// Contribution of one revision or one previously missing observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseContribution {
    /// Latest publication at the new cutoff.
    pub id: String,
    /// Superseded publication for revisions, null for new observations.
    pub previous_id: Option<String>,
    /// Published change or surprise relative to the revised prior, in series units.
    pub surprise: f64,
    /// Conditional projection coefficient in target units per series unit.
    pub weight: f64,
    /// Weight times surprise, in target units.
    pub impact: f64,
}

/// Sequential attribution of a mixed-frequency nowcast revision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsFit {
    /// Target estimate at the previous cutoff.
    pub prior: f64,
    /// Change from updating previously released values at frozen parameters.
    pub revision: f64,
    /// Change from conditioning jointly on newly available observations.
    pub news: f64,
    /// Remaining change from refitting parameters and training transformations.
    pub refit: f64,
    /// Target estimate at the current cutoff, in original units.
    pub current: f64,
    /// Changed cells in chronological and declared series order.
    pub contributions: Vec<ReleaseContribution>,
}

// At any fixed mask the conditional mean in centered units is linear in
// observations. Unit impulses yield the exact joint gain, even when several
// new series are highly correlated. No ordering-dependent sequential surprises.
fn weight(old: &Estimated, v: &Vintage<'_>, target: usize, index: usize) -> Result<f64> {
    if v.cells[target].is_some() {
        return Ok(f64::from(index == target));
    }
    let mut impulse: Vec<_> = v.cells.iter().map(|x| x.map(|_| 0.)).collect();
    impulse[index] = Some(1.);
    let path = kalman(&impulse, &old.system)?;
    let k = path.states;
    let j = target % v.width;
    let t = target / v.width;
    let gain = scaled_dot(
        &old.system.observation[j * k..(j + 1) * k],
        &path.smoothed_mean[t * k..(t + 1) * k],
    )
    .map_err(|err| map_core_numeric("Dynamic factor news gain sum overflowed", err))?;
    Ok(gain * old.scales[j] / old.scales[index % v.width])
}

// Revise only cells that existed before, then add all newly released
// observations jointly, keeping scaling and parameters fixed at both steps.
fn freeze<'a>(
    old: &Estimated,
    before: &Vintage<'_>,
    after: &Vintage<'a>,
) -> Result<(Vintage<'a>, KalmanFit, KalmanFit)> {
    let revised = Vintage {
        width: before.width,
        months: before.months,
        names: before.names.clone(),
        first_month: before.first_month,
        cells: before
            .cells
            .iter()
            .zip(&after.cells)
            .map(|(a, b)| a.and(*b))
            .collect(),
    };
    let updated = old.filter(&revised)?;
    Ok((revised, updated, old.filter(after)?))
}

// Borrower replay only needs the three intermediate levels. Reuse a single
// prior fit and two filters across all quarterly targets and both horizons.
pub(crate) fn quarter_updates(
    model: &DynamicFactorSpec,
    previous: &DynamicFactorSpec,
    quarters: usize,
    targets: &[String],
) -> Result<Vec<[f64; 3]>> {
    let before = Vintage::new(previous, previous.cutoff)?;
    let after = Vintage::new(model, model.cutoff)?;
    let old = em::estimate(model, &before)?;
    let (revised, updated, conditioned) = freeze(&old, &before, &after)?;
    quarterly_cells(model, &after, quarters, targets)?
        .into_iter()
        .map(|index| {
            Ok([
                old.moments(&before, index, &old.fit)?.0,
                old.moments(&revised, index, &updated)?.0,
                old.moments(&after, index, &conditioned)?.0,
            ])
        })
        .collect()
}

/// Attribute a target revision to revised data, new releases and a refit.
///
/// Previously observed cells change first. Each new observation is compared
/// with its expectation given those revisions, then all new releases are
/// conditioned on jointly. Both steps freeze the previous parameters and
/// scaling. Summing all impacts and the refit reproduces the target change.
///
/// # Arguments
///
/// * `spec` - [`crate::NewsSpec`] identifies a target series and reference month on one
///   model grid. Supply the full archive including earlier versions, a
///   `previous_cutoff` strictly before the current model cutoff and enough observations
///   to fit both vintages. Both cutoffs are inclusive publication days since
///   1970-01-01.
///
/// # Returns
///
/// Previous and current target levels and the signed effects of revisions,
/// new observations and refitting in target units. Each changed cell has a
/// surprise in its own units and an impact in target units. To aggregate
/// these effects by source, use [`crate::grouped_news()`].
///
/// # Errors
///
/// Rejects invalid targets and vintage dates, insufficient data or failed
/// convergence in either vintage and unreconciled numerical contributions.
///
/// # References
///
/// Bańbura and Modugno (2014), [Maximum likelihood estimation of factor models
/// on datasets with arbitrary pattern of missing data](https://doi.org/10.1002/jae.2306),
/// motivate the joint news projection. Revision effects are calculated first
/// and the parameter refit is reported separately.
pub fn news(spec: &NewsSpec) -> Result<NewsFit> {
    let model = &spec.nowcast.model;
    if spec.previous_cutoff >= model.cutoff {
        return Err(invalid("previous cutoff must precede current cutoff"));
    }
    let before = Vintage::new(model, spec.previous_cutoff)?;
    let after = Vintage::new(model, model.cutoff)?;
    let target = before.target(&spec.nowcast)?;
    let old = em::estimate(model, &before)?;
    let prior = old.moments(&before, target, &old.fit)?.0;
    let (revised, updated, conditioned) = freeze(&old, &before, &after)?;
    let pre_news = old.moments(&revised, target, &updated)?.0;
    let post_news = old.moments(&after, target, &conditioned)?.0;
    let changed = after
        .cells
        .iter()
        .zip(&before.cells)
        .filter(|(after_cell, before_cell)| after_cell.is_some() && *after_cell != *before_cell)
        .count();
    let k = old.fit.states;
    let work = changed
        .saturating_mul(after.months)
        .saturating_mul(k)
        .saturating_mul(k)
        .saturating_mul(k);
    crate::check_work(work, "Dynamic factor news")?;
    let mut contributions = Vec::new();
    let map_sum = |err| map_core_numeric("Dynamic factor news sum overflowed", err);
    let mut sums = [NeumaierAccumulator::new(); 2];
    for (index, cell) in after.cells.iter().enumerate() {
        let Some(row) = cell else { continue };
        let previous = before.cells[index];
        if previous == *cell {
            continue;
        }
        let (baseline, mask) = if let Some(obs) = previous {
            (obs.value, &revised)
        } else {
            (old.moments(&revised, index, &updated)?.0, &after)
        };
        let surprise = row.value - baseline;
        let weight = weight(&old, mask, target, index)?;
        let impact = weight * surprise;
        sums[usize::from(previous.is_none())]
            .add(impact)
            .map_err(map_sum)?;
        contributions.push(ReleaseContribution {
            id: row.id.clone(),
            previous_id: previous.map(|r| r.id.clone()),
            surprise,
            weight,
            impact,
        });
    }
    let sums = [
        sums[0].get_total().map_err(map_sum)?,
        sums[1].get_total().map_err(map_sum)?,
    ];
    let new = em::estimate(model, &after)?;
    let current = new.moments(&after, target, &new.fit)?.0;
    let refit = current - post_news;
    let scale = old.scales[target % before.width]
        .max(prior.abs())
        .max(pre_news.abs())
        .max(post_news.abs());
    if !refit.is_finite()
        || (pre_news - prior - sums[0]).abs() > 1e-8 * scale
        || (post_news - pre_news - sums[1]).abs() > 1e-8 * scale
    {
        return Err(Error::Computation(
            "Dynamic factor news failed to reconcile".into(),
        ));
    }
    Ok(NewsFit {
        prior,
        revision: sums[0],
        news: sums[1],
        refit,
        current,
        contributions,
    })
}
