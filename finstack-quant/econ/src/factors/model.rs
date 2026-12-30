//! Monthly factors support measurements at several frequencies. A series'
//! aggregation rule maps latent months to a reference cell. A publication
//! day then determines whether that cell is visible to a decision maker.

use super::em;
use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How a series measures the monthly common factors, newest month first.
///
/// Every rule except `Monthly` is eligible only in reference months `3q + 2`
/// for fiscal quarter ordinal q. The release can arrive on a later date.
/// Use the same rule for all vintages of a series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FactorAggregation {
    /// One observation per month when released.
    Monthly,
    /// Quarter-end stock, loading on the closing month only.
    Stock,
    /// Quarterly flow, summing the closing month and the two preceding monthly flows.
    Sum,
    /// Quarterly level, equally weighting the closing month and the preceding two levels.
    Average,
    /// Quarter-on-quarter log growth from monthly log changes with weights
    /// (1, 2, 3, 2, 1) / 3. Supply decimal log changes without annualizing.
    Growth,
}

impl FactorAggregation {
    pub(crate) fn weights(self) -> &'static [f64] {
        match self {
            Self::Monthly | Self::Stock => &[1.],
            Self::Sum => &[1., 1., 1.],
            Self::Average => &[1. / 3.; 3],
            Self::Growth => &[1. / 3., 2. / 3., 1., 2. / 3., 1. / 3.],
        }
    }

    pub(crate) fn eligible(self, month: i32) -> bool {
        self == Self::Monthly || month.rem_euclid(3) == 2
    }
}

/// One measured series, with fixed units across releases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorSeries {
    /// Unique, nonblank identifier matching the release archive.
    pub name: String,
    /// Frequency and aggregation of the monthly latent process.
    pub aggregation: FactorAggregation,
}

/// One vintage of a measured monthly or quarterly observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorRelease {
    /// Unique identifier of this particular publication.
    pub id: String,
    /// Series identifier in the model's declared order.
    pub name: String,
    /// Monthly ordinal, three times the fiscal quarter plus 0, 1 or 2.
    /// Quarterly observations use the closing month (offset 2).
    pub month: i32,
    /// First observable day in days since 1970-01-01.
    pub available: i32,
    /// Finite published amount in the series' own units.
    pub value: f64,
}

/// Estimation window and point-in-time mixed-frequency release archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicFactorSpec {
    /// Output order. Supply more monthly indicators than latent factors.
    pub series: Vec<FactorSeries>,
    /// Unsorted archive. Latest available publication per series and month wins.
    pub releases: Vec<FactorRelease>,
    /// First inclusive monthly ordinal of a grid spanning at least three months.
    pub first_month: i32,
    /// Last inclusive monthly ordinal. Keep pending months on the grid.
    pub last_month: i32,
    /// Inclusive information cutoff in days since 1970-01-01.
    pub cutoff: i32,
    /// Positive rank supported by the monthly indicators. Each series needs
    /// at least this many observations plus two at the selected cutoff.
    pub factors: usize,
    /// Positive EM update budget per estimation cutoff. Exhaustion before
    /// convergence fails the fit.
    pub max_iterations: usize,
    /// Positive convergence tolerance below one on the likelihood change
    /// divided by one plus the absolute previous standardized likelihood.
    pub tolerance: f64,
}

/// Estimated AR(1) factors and loadings from one information vintage.
///
/// Use `source_ids` to distinguish released observations from missing cells.
/// Both state paths use parameters fitted across the selected vintage.
/// Only the smoothed path also conditions earlier states on later measurements.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicFactorFit {
    /// Series names in declared order, the inner axis of `source_ids`.
    pub names: Vec<String>,
    /// First monthly ordinal of the grid, the month of the first `source_ids` row.
    pub first_month: i32,
    /// Release identifiers by month then series, null for missing cells.
    pub source_ids: Vec<Option<String>>,
    /// Training means in original series units.
    pub means: Vec<f64>,
    /// Training sample standard deviations in original units.
    pub scales: Vec<f64>,
    /// Factor autoregressive coefficients in initialization order.
    pub persistence: Vec<f64>,
    /// Series by factor slopes in original units per aggregated factor.
    pub loadings: Vec<Vec<f64>>,
    /// White measurement error variances in the squared units of each series.
    pub residual_variance: Vec<f64>,
    /// Month by factor, conditioned on measurements through that month at
    /// this vintage's parameters. Refit by vintage for historical decisions.
    pub filtered: Vec<Vec<f64>>,
    /// Retrospective month by factor estimates using the full selected vintage.
    pub smoothed: Vec<Vec<f64>>,
    /// Gaussian log likelihood of observed cells in original measurement units.
    pub log_likelihood: f64,
    /// Number of completed EM updates at convergence.
    pub iterations: usize,
}

/// One target cell to estimate at a publication cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorNowcastSpec {
    /// Joint indicator and target archive, including pending periods.
    pub model: DynamicFactorSpec,
    /// Declared series whose original units should be returned.
    pub target: String,
    /// Target month on the grid, a closing month for quarterly measurements.
    pub month: i32,
}

/// Conditional estimate for one release at the specified cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorNowcastFit {
    /// Published value when known, otherwise the conditional observation mean.
    pub value: f64,
    /// Model variance in squared target units at fixed fitted parameters,
    /// including measurement noise for unpublished outcomes. Zero once known.
    /// This is distinct from empirical coverage measured by vintage replay.
    pub variance: f64,
    /// Selected publication when known, null for an estimate.
    pub observed_id: Option<String>,
    /// Parameter estimates, release mask and factor paths used for the estimate.
    pub model: DynamicFactorFit,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("Dynamic factors: {message}"))
}

pub(crate) struct Vintage<'a> {
    pub(crate) cells: Vec<Option<&'a FactorRelease>>,
    pub(crate) width: usize,
    pub(crate) months: usize,
    pub(crate) names: Vec<String>,
    pub(crate) first_month: i32,
}

impl<'a> Vintage<'a> {
    pub(crate) fn new(spec: &'a DynamicFactorSpec, cutoff: i32) -> Result<Self> {
        let width = spec.series.len();
        let months = usize::try_from(i64::from(spec.last_month) - i64::from(spec.first_month) + 1)
            .map_err(|_| invalid("reversed or excessive monthly grid"))?;
        if months < 3
            || spec.factors == 0
            || spec.max_iterations == 0
            || !(0. < spec.tolerance && spec.tolerance < 1.)
            || spec
                .series
                .iter()
                .filter(|s| s.aggregation == FactorAggregation::Monthly)
                .count()
                <= spec.factors
        {
            return Err(invalid(
                "need at least three months, more monthly series than positive rank, positive iterations and tolerance in (0, 1)",
            ));
        }
        let k = spec.factors.saturating_mul(5);
        check_workspace(
            months
                .saturating_mul(
                    width
                        .saturating_mul(24)
                        .saturating_add(k.saturating_mul(k).saturating_mul(12)),
                )
                .saturating_add(width.saturating_mul(width).saturating_mul(40))
                .saturating_add(spec.releases.len().saturating_mul(16)),
        )?;
        Self::select(
            &spec.series,
            &spec.releases,
            spec.first_month,
            spec.last_month,
            cutoff,
        )
    }

    pub(crate) fn select(
        series: &[FactorSeries],
        releases: &'a [FactorRelease],
        first_month: i32,
        last_month: i32,
        cutoff: i32,
    ) -> Result<Self> {
        let width = series.len();
        let months = usize::try_from(i64::from(last_month) - i64::from(first_month) + 1)
            .map_err(|_| invalid("reversed or excessive monthly grid"))?;
        if width == 0 || months == 0 {
            return Err(invalid("empty release grid"));
        }
        check_workspace(
            months
                .saturating_mul(width)
                .saturating_mul(2)
                .saturating_add(releases.len().saturating_mul(16)),
        )?;
        let names: Vec<_> = series.iter().map(|s| s.name.clone()).collect();
        check_names(&names, false)?;
        let positions: BTreeMap<_, _> = names
            .iter()
            .enumerate()
            .map(|(i, name)| (name, i))
            .collect();
        let mut cells: Vec<Option<&FactorRelease>> = vec![None; months * width];
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for row in releases {
            let &index = positions
                .get(&row.name)
                .ok_or_else(|| invalid("unknown release series"))?;
            if row.id.trim().is_empty()
                || !ids.insert(&row.id)
                || !keys.insert((index, row.month, row.available))
                || !row.value.is_finite()
                || !series[index].aggregation.eligible(row.month)
            {
                return Err(invalid(
                    "require distinct IDs, unique finite dated revisions and valid quarter ends",
                ));
            }
            if row.available <= cutoff && (first_month..=last_month).contains(&row.month) {
                let t = (i64::from(row.month) - i64::from(first_month)) as usize;
                let cell = &mut cells[t * width + index];
                if cell.is_none_or(|old| old.available < row.available) {
                    *cell = Some(row);
                }
            }
        }
        Ok(Self {
            cells,
            width,
            months,
            names,
            first_month,
        })
    }

    pub(crate) fn target(&self, spec: &FactorNowcastSpec) -> Result<usize> {
        let col = spec
            .model
            .series
            .iter()
            .position(|s| s.name == spec.target && s.aggregation.eligible(spec.month))
            .ok_or_else(|| {
                invalid("target must name a series and use a valid observation month")
            })?;
        if !(spec.model.first_month..=spec.model.last_month).contains(&spec.month) {
            return Err(invalid("target month lies outside the grid"));
        }
        Ok((i64::from(spec.month) - i64::from(spec.model.first_month)) as usize * self.width + col)
    }
}

/// Estimate monthly Gaussian AR(1) factors from a ragged release archive.
///
/// PCA initializes the loadings from the standardized monthly columns with
/// missing values set to their training means for initialization alone. Each
/// factor has a unit innovation variance and independent standard normal
/// initial states including presample lags. EM fits the measurement variances
/// and loadings on observed cells only. The absolute AR coefficient is at
/// most 0.999 and measurement variance is at least 1e-8 on the standardized
/// scale. Pure forecast months do not enter PCA or EM. Signs and order start
/// from PCA, so compare common components across different fits.
///
/// # Arguments
///
/// * `spec` - [`crate::DynamicFactorSpec`] defines an inclusive grid of at least three
///   months. Match every release to its declared series and reference month and give
///   its publication day since 1970-01-01. At the inclusive cutoff each series needs at
///   least `factors + 2` visible cells. Choose a positive rank below the monthly
///   indicator count, a positive EM iteration limit and a relative tolerance in `(0,
///   1)`.
///
/// # Returns
///
/// Loadings and observation noise in series units and squared series units,
/// plus monthly filtered and smoothed factor paths. `source_ids` records the
/// winning version of each visible cell. For a target in observation units,
/// use [`crate::factor_nowcast()`].
///
/// # Errors
///
/// Rejects invalid or ambiguous vintages, insufficient support, constant
/// series, numerical rank failures, excessive workspace and failed convergence.
///
/// # References
///
/// Bańbura and Modugno (2014), [Maximum likelihood estimation of factor models
/// on datasets with arbitrary pattern of missing data](https://doi.org/10.1002/jae.2306),
/// give the missing-data EM framework. This specification uses independent
/// factor AR(1) transitions and white measurement errors. The growth rule
/// uses the log-linear approximation of Mariano and Murasawa (2003),
/// [A new coincident index of business cycles based on monthly and quarterly series](https://doi.org/10.1002/jae.695).
pub fn dynamic_factor(spec: &DynamicFactorSpec) -> Result<DynamicFactorFit> {
    let vintage = Vintage::new(spec, spec.cutoff)?;
    let estimated = em::estimate(spec, &vintage)?;
    estimated.report(&vintage)
}

/// Estimate one mixed-frequency observation given the entire selected vintage.
///
/// # Arguments
///
/// * `spec` - [`crate::FactorNowcastSpec`] combines the full model archive with one
///   exact series label and a reference month on its grid. Quarterly targets use
///   closing months `3q + 2`. The model cutoff selects available versions across the
///   whole grid. Keep a pending target month on the grid even if the corresponding
///   release is absent.
///
/// # Returns
///
/// The target in published units and its conditional observation variance
/// at fixed parameters. A known target returns its selected release ID,
/// exact published value and zero variance. For an unreleased target the
/// ID is absent and variance includes measurement noise.
///
/// # Errors
///
/// Reports the estimation errors of [`crate::dynamic_factor()`] and rejects unknown
/// targets, invalid months and unrepresentable conditional moments.
///
/// # References
///
/// Giannone, Reichlin and Small (2008), [Nowcasting: The real-time informational
/// content of macroeconomic data](https://doi.org/10.1016/j.jmoneco.2008.05.010),
/// motivate conditioning on releases with different publication delays.
/// This function returns model-based observation uncertainty at one cutoff.
pub fn factor_nowcast(spec: &FactorNowcastSpec) -> Result<FactorNowcastFit> {
    let vintage = Vintage::new(&spec.model, spec.model.cutoff)?;
    let index = vintage.target(spec)?;
    let estimated = em::estimate(&spec.model, &vintage)?;
    let (value, variance) = estimated.moments(&vintage, index, &estimated.fit)?;
    Ok(FactorNowcastFit {
        value,
        variance,
        observed_id: vintage.cells[index].map(|r| r.id.clone()),
        model: estimated.report(&vintage)?,
    })
}

// The same grid and columns drive live measurement, historical refits and news.
pub(super) fn quarterly_cells(
    model: &DynamicFactorSpec,
    vintage: &Vintage<'_>,
    quarters: usize,
    targets: &[String],
) -> Result<Vec<usize>> {
    let mut indices = Vec::new();
    for lag in (0..quarters).rev() {
        let t = vintage
            .months
            .checked_sub(1 + lag * 3)
            .ok_or_else(|| invalid("missing quarterly grid"))?;
        for name in targets {
            let col = model
                .series
                .iter()
                .position(|s| s.name == *name && s.aggregation != FactorAggregation::Monthly)
                .ok_or_else(|| invalid("missing quarterly target"))?;
            indices.push(t * vintage.width + col);
        }
    }
    Ok(indices)
}

pub(crate) struct QuarterBlock<'a> {
    pub(crate) values: Vec<f64>,
    vintage: Vintage<'a>,
    estimated: em::Estimated,
}

impl QuarterBlock<'_> {
    pub(crate) fn report(&self) -> Result<DynamicFactorFit> {
        self.estimated.report(&self.vintage)
    }
}

// Keep the smoothed moments needed for estimates. Only the live vintage
// calls report(), which copies release IDs and the complete factor paths.
pub(crate) fn quarter_block<'a>(
    model: &'a DynamicFactorSpec,
    quarters: usize,
    targets: &[String],
) -> Result<Option<QuarterBlock<'a>>> {
    let vintage = Vintage::new(model, model.cutoff)?;
    let Some(estimated) = em::try_estimate(model, &vintage)? else {
        return Ok(None);
    };
    let values = quarterly_cells(model, &vintage, quarters, targets)?
        .into_iter()
        .map(|index| {
            estimated
                .moments(&vintage, index, &estimated.fit)
                .map(|m| m.0)
        })
        .collect::<Result<_>>()?;
    Ok(Some(QuarterBlock {
        values,
        vintage,
        estimated,
    }))
}
