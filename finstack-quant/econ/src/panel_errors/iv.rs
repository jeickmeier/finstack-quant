//! Panel transformations over the shared k-class structural estimator.

use super::estimation::{Sample, columns};
use crate::{
    Covariance, IvRelevance, KClassFit, KClassMethod, KClassSpec, PanelIndex, k_class, panel,
};
use finstack_quant_core::{
    Error, Result,
    math::{stats::mean, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Identification and transformation used by panel two-stage least squares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelIvMethod {
    /// Instrument adjacent changes with changes in the excluded instruments.
    FirstDifference,
    /// Within and between instruments for an equation with random intercepts.
    ErrorComponents,
    /// Internal instruments for regressors correlated with random intercepts.
    HausmanTaylor,
}

/// Data and regressor partitions for panel instrumental variables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelIvSpec {
    /// Finite outcomes in original row order.
    pub y: Vec<f64>,
    /// Flat row-major structural predictors, excluding the constant.
    pub x: Vec<f64>,
    /// Unique labels in predictor order, including endogenous predictors.
    pub names: Vec<String>,
    /// Flat row-major excluded instruments, empty for Hausman–Taylor.
    pub z: Vec<f64>,
    /// Excluded instrument labels in column order, disjoint from predictor names.
    pub instruments: Vec<String>,
    /// Nonempty subset of predictor names endogenous to the error. For
    /// Hausman–Taylor these may correlate with unit effects only.
    pub endogenous: Vec<String>,
    /// All and only the predictors constant within every unit.
    pub invariant: Vec<String>,
    /// Unique entity and period keys. No time effects are absorbed.
    pub panel: PanelIndex,
    /// Include a leading exogenous constant in level models.
    pub intercept: bool,
    /// Identification assumptions and sample transformation.
    pub method: PanelIvMethod,
    /// Unit-effect variance divided by idiosyncratic variance, finite and
    /// nonnegative. Omit for residual moments or first differences.
    pub variance_ratio: Option<f64>,
}

/// Transformed two-stage least squares and the sample used in both stages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelIvFit {
    /// Coefficient labels in original predictor order with any intercept first.
    pub names: Vec<String>,
    /// Structural coefficients, in original response units per predictor unit.
    pub coefficients: Vec<f64>,
    /// Entity-clustered CR1 covariance in coefficient order, conditional on the ratio.
    pub covariance: Vec<Vec<f64>>,
    /// Transformed structural residuals in retained row order.
    pub residuals: Vec<f64>,
    /// Original zero-based row indices, the later date for each difference.
    pub rows: Vec<usize>,
    /// All entity codes, in ascending order, including entities without adjacent dates.
    pub entities: Vec<i32>,
    /// Available adjacent pairs per entity before transformation.
    pub pair_counts: Vec<usize>,
    /// Additional instrument columns beyond exogenous controls, in projection order.
    pub instruments: Vec<String>,
    /// Rank of the full transformed instrument design, including exogenous controls.
    pub instrument_rank: usize,
    /// Rank of the projected endogenous variables after conditioning on controls.
    pub first_stage_rank: usize,
    /// Partial strength and entity-clustered relevance tests in endogenous column order.
    pub first_stage: Vec<IvRelevance>,
    /// Supplied or estimated variance ratio, absent for first differences.
    pub variance_ratio: Option<f64>,
    /// Fraction of each entity mean removed, empty for first differences.
    pub theta: Vec<f64>,
}

/// Estimate a panel equation by transformed, entity-clustered 2SLS.
///
/// First differences retain exact consecutive periods only. For level models
/// the GLS transformation preserves deviations and scales means by
/// `1 / sqrt(1 + T_i × variance_ratio)`. A missing ratio uses structural
/// residuals from a preliminary unweighted IV regression. The idiosyncratic
/// variance is the within sum of squares divided by N−G. The unit variance
/// is the nonnegative part of the average squared unit mean less its
/// idiosyncratic variance contribution.
///
/// # Arguments
///
/// * `spec` - Outcome, predictors, excluded instruments and panel keys in
///   identical row order, explicit partitions, estimator and optional
///   variance ratio. Excluded instruments are strict exogenous variables
///   for error components and absent for Hausman–Taylor.
///
/// # Errors
///
/// Rejects inconsistent partitions, unsupported intercepts, insufficient
/// consecutive pairs, unidentified coefficients or failed variance estimation.
pub fn panel_iv(spec: &PanelIvSpec) -> Result<PanelIvFit> {
    let data = columns(&spec.x, &spec.y, &spec.panel, &spec.names, spec.intercept)?;
    let mut rows: Vec<_> = (0..spec.y.len()).collect();
    let sample = Sample::new(&spec.panel, &rows)?;
    let names = crate::with_intercept_name(&spec.names, spec.intercept);
    validate(spec, &sample, &data[1..], &names)?;
    let mut model = Equation::new(spec, &names, data);
    let mut ratio = None;
    let mut theta = vec![];
    let excluded: Vec<_> = panel::columns_of(&spec.z, spec.instruments.len()).collect();
    if spec.method == PanelIvMethod::FirstDifference {
        let mut pairs: Vec<_> = sample.groups.iter().flat_map(|g| sample.pairs(g)).collect();
        pairs.sort_unstable_by_key(|&(_, i)| i);
        rows = pairs.iter().map(|&(_, i)| i).collect();
        if rows.len() <= names.len() {
            return Err(Error::Validation(
                "Too few consecutive observations for panel IV".into(),
            ));
        }
        model.instruments = excluded;
        model.instrument_names = spec.instruments.clone();
        for column in model.data.iter_mut().chain(&mut model.instruments) {
            *column = pairs.iter().map(|&(a, b)| column[b] - column[a]).collect();
        }
    } else {
        model.level_instruments(spec, &sample, &names, &excluded)?;
        let value = if let Some(ratio) = spec.variance_ratio {
            ratio
        } else {
            let pilot = model.fit(spec, &rows)?;
            estimate_ratio(&sample, &pilot.residuals, &spec.y)?
        };
        ratio = Some(value);
        theta = model.transform(&sample, value)?;
    }
    let fit = model.fit(spec, &rows)?;
    let mut position = vec![0; names.len()];
    for (i, &j) in model.order.iter().enumerate() {
        position[j] = i;
    }
    Ok(PanelIvFit {
        names,
        coefficients: position.iter().map(|&i| fit.coefficients[i]).collect(),
        covariance: position
            .iter()
            .map(|&i| position.iter().map(|&j| fit.covariance[i][j]).collect())
            .collect(),
        residuals: fit.residuals,
        rows,
        pair_counts: sample.pair_counts(),
        entities: sample.entities,
        instruments: model.instrument_names,
        instrument_rank: fit.instrument_rank,
        first_stage_rank: fit.first_stage_rank,
        first_stage: fit.first_stage,
        variance_ratio: ratio,
        theta,
    })
}

fn invariant(sample: &Sample, column: &[f64]) -> bool {
    sample.groups.iter().all(|group| {
        let first = column[group[0]];
        group.iter().all(|&i| (column[i] - first).abs() <= 0.)
    })
}

fn validate(spec: &PanelIvSpec, sample: &Sample, x: &[Vec<f64>], names: &[String]) -> Result<()> {
    if spec.panel.time_effects
        || spec.endogenous.is_empty()
        || spec.y.len().checked_mul(spec.instruments.len()) != Some(spec.z.len())
        || spec
            .variance_ratio
            .is_some_and(|v| !v.is_finite() || v < 0.)
    {
        return Err(Error::Validation("Panel IV requires aligned data without time effects, endogenous regressors and a valid variance ratio".into()));
    }
    let labels: Vec<_> = spec
        .names
        .iter()
        .chain(&spec.instruments)
        .cloned()
        .collect();
    crate::check_names(&labels, true)?;
    crate::check_workspace(
        spec.y
            .len()
            .saturating_mul(labels.len().saturating_add(1))
            .saturating_mul(20),
    )?;
    crate::check_finite(&spec.z)?;
    for subset in [&spec.endogenous, &spec.invariant] {
        crate::check_names(subset, true)?;
        if subset.iter().any(|s| !spec.names.contains(s)) {
            return Err(Error::Validation(
                "Panel IV partitions must name included regressors".into(),
            ));
        }
    }
    for (name, column) in names.iter().zip(x).skip(usize::from(spec.intercept)) {
        if spec.invariant.contains(name) != invariant(sample, column) {
            return Err(Error::Validation(format!(
                "Incorrect time-invariant partition for {name}"
            )));
        }
    }
    if spec.method == PanelIvMethod::FirstDifference
        && (spec.intercept || !spec.invariant.is_empty() || spec.variance_ratio.is_some())
    {
        return Err(Error::Validation(
            "First differences exclude constants, invariant regressors and variance ratios".into(),
        ));
    }
    if spec.method == PanelIvMethod::HausmanTaylor {
        let varying_exogenous = spec
            .names
            .iter()
            .filter(|s| !spec.endogenous.contains(s) && !spec.invariant.contains(s))
            .count();
        let fixed_endogenous = spec
            .endogenous
            .iter()
            .filter(|s| spec.invariant.contains(s))
            .count();
        if !spec.instruments.is_empty() || fixed_endogenous > varying_exogenous {
            return Err(Error::Validation("Hausman–Taylor uses internal instruments and needs at least one varying exogenous regressor per invariant endogenous regressor".into()));
        }
    } else if spec.instruments.len() < spec.endogenous.len() {
        return Err(Error::Validation(
            "Panel IV needs at least one excluded instrument per endogenous regressor".into(),
        ));
    }
    Ok(())
}

struct Equation {
    // Outcome first, then structural regressors in original order.
    data: Vec<Vec<f64>>,
    order: Vec<usize>,
    controls: Vec<String>,
    treatments: Vec<String>,
    instruments: Vec<Vec<f64>>,
    instrument_names: Vec<String>,
}

impl Equation {
    fn new(spec: &PanelIvSpec, names: &[String], data: Vec<Vec<f64>>) -> Self {
        let (mut order, treatments): (Vec<_>, Vec<_>) =
            (0..names.len()).partition(|&i| !spec.endogenous.contains(&names[i]));
        let controls = order.iter().map(|&i| names[i].clone()).collect();
        let treatment_names = treatments.iter().map(|&i| names[i].clone()).collect();
        order.extend(treatments);
        Self {
            data,
            order,
            controls,
            treatments: treatment_names,
            instruments: vec![],
            instrument_names: vec![],
        }
    }

    fn fit(&self, spec: &PanelIvSpec, rows: &[usize]) -> Result<KClassFit> {
        let matrix = |cols: &[usize]| {
            (0..rows.len())
                .flat_map(|i| cols.iter().map(move |&j| self.data[1 + j][i]))
                .collect()
        };
        let (controls, treatments) = self.order.split_at(self.controls.len());
        k_class(&KClassSpec {
            y: self.data[0].clone(),
            controls: matrix(controls),
            treatments: matrix(treatments),
            instruments: panel::row_major(&self.instruments),
            control_names: self.controls.clone(),
            treatment_names: self.treatments.clone(),
            instrument_names: self.instrument_names.clone(),
            intercept: false,
            method: KClassMethod::Fixed { kappa: 1. },
            covariance: Covariance::Cr1,
            clusters: Some(rows.iter().map(|&i| spec.panel.entities[i]).collect()),
        })
    }

    fn level_instruments(
        &mut self,
        spec: &PanelIvSpec,
        sample: &Sample,
        names: &[String],
        excluded: &[Vec<f64>],
    ) -> Result<()> {
        // For each varying exogenous control, the control itself and its
        // deviation span the same space as its mean and deviation. The
        // shared estimator includes every control in the first stage.
        for (name, column) in names
            .iter()
            .zip(&self.data[1..])
            .skip(usize::from(spec.intercept))
        {
            if spec.invariant.contains(name)
                || (spec.method != PanelIvMethod::HausmanTaylor && spec.endogenous.contains(name))
            {
                continue;
            }
            let mut within = column.clone();
            for group in &sample.groups {
                let average = group_mean(column, group)?;
                for &i in group {
                    within[i] -= average;
                }
            }
            self.instruments.push(within);
            self.instrument_names.push(format!("within::{name}"));
        }
        for (name, column) in spec.instruments.iter().zip(excluded) {
            let mut between = column.clone();
            let mut within = column.clone();
            for group in &sample.groups {
                let average = group_mean(column, group)?;
                for &i in group {
                    between[i] = average;
                    within[i] -= average;
                }
            }
            if !invariant(sample, column) {
                self.instruments.push(within);
                self.instrument_names.push(format!("within::{name}"));
            }
            self.instruments.push(between);
            self.instrument_names.push(format!("between::{name}"));
        }
        Ok(())
    }

    fn transform(&mut self, sample: &Sample, ratio: f64) -> Result<Vec<f64>> {
        let mut theta = vec![];
        for group in &sample.groups {
            let factor = crate::ensure_finite_computation(
                1. + ratio * group.len() as f64,
                "Panel variance scale overflowed",
            )?
            .sqrt()
            .recip();
            theta.push(1. - factor);
            for column in self.data.iter_mut().chain(&mut self.instruments) {
                let average = group_mean(column, group)?;
                for &i in group {
                    column[i] = factor.mul_add(average, column[i] - average);
                }
            }
        }
        Ok(theta)
    }
}

fn group_mean(column: &[f64], group: &[usize]) -> Result<f64> {
    let values = group.iter().map(|&i| column[i]).collect::<Vec<_>>();
    mean(&values)?.ok_or_else(|| Error::Validation("Empty panel unit".into()))
}

fn estimate_ratio(sample: &Sample, errors: &[f64], y: &[f64]) -> Result<f64> {
    let df = errors.len() - sample.groups.len();
    if df == 0 {
        return Err(Error::Validation(
            "Variance estimation requires repeated observations".into(),
        ));
    }
    let mut means = vec![];
    let mut rss = vec![];
    for group in &sample.groups {
        let average = group_mean(errors, group)?;
        means.push((average, group.len() as f64));
        rss.push(neumaier_sum(group.iter().map(|&i| {
            let deviation = errors[i] - average;
            deviation * deviation
        }))?);
    }
    let variance = neumaier_sum(rss)? / df as f64;
    if variance.sqrt() <= crate::regression::linear::residual_tolerance(y, false) {
        return Err(Error::Validation(
            "Unresolved idiosyncratic variance".into(),
        ));
    }
    let unit = neumaier_sum(means.iter().map(|&(m, n)| m * m - variance / n))? / means.len() as f64;
    crate::ensure_finite_computation(unit.max(0.) / variance, "Panel variance ratio overflowed")
}
