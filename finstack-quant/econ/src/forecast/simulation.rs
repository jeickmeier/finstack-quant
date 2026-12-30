//! Direct conditional quantiles and fixed-parameter predictive path simulation.
//! The caller freezes the training dates, horizon and slot before fitting.

use crate::{ArdlFit, MacroPath, check_names, check_workspace, forecast::ardl::Recursion};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{normalized_covariance, symmetric_eigen},
        random::Pcg64Rng,
        stats::{correlation, mean, quantile_sorted},
    },
};
use nalgebra::{DMatrix, DVector, DVectorViewMut};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const BLOCK: usize = 4;

/// Fixed-parameter forecast simulation with independent macro and borrower streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimulationSpec {
    /// Unsigned seed shared across paired scenarios with the same axes and training sample.
    pub seed: u32,
    /// Requested number of joint paths, at least two. No failed draws are replaced.
    pub replications: usize,
    /// Include complete simulated values in replication order for each reported target.
    /// Defaults to false. Summaries do not depend on this choice.
    #[serde(default)]
    pub retain_draws: bool,
}

impl SimulationSpec {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.replications < 2 {
            return Err(Error::Validation(
                "simulation requires at least two replications".into(),
            ));
        }
        check_workspace(self.replications.saturating_mul(16))
    }
}

/// Quantile summary before attaching the levels to a scoreable point.
#[derive(Debug, PartialEq, Default)]
pub(crate) struct Summary {
    pub p10: Option<f64>,
    pub p50: Option<f64>,
    pub p90: Option<f64>,
    pub diagnostics: PredictiveDistribution,
}

/// Draw diagnostics. Predictive levels live on the forecast point.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictiveDistribution {
    /// Fraction of simulated outcomes strictly below zero, absent on a failed draw.
    pub negative_frequency: Option<f64>,
    /// Seed of the joint simulation, absent for a weighted mixture.
    pub seed: Option<u32>,
    /// Number of attempted simulation paths.
    pub replications: usize,
    /// Number of paths with finite target values.
    pub successful: usize,
    /// Count of available four-quarter aligned residual blocks before sampling.
    pub blocks: usize,
    /// Failed draws by cause. Any failure suppresses all simulated summaries.
    pub failures: BTreeMap<String, usize>,
    /// Optional simulated target values, unsorted for paired scenario comparisons.
    pub draws: Option<Vec<f64>>,
}

/// Sample diagnostic for the assumed independence of future macro and borrower shocks.
/// A small historical correlation does not establish independence.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidualDependence {
    /// Number of common training quarters used for every correlation.
    pub n_obs: usize,
    /// Number of borrower and macro column pairs with defined Pearson correlation.
    pub pairs: usize,
    /// Largest absolute contemporaneous correlation, absent when all pairs are undefined.
    pub max_absolute_correlation: Option<f64>,
}

fn width(history: &BTreeMap<i32, Vec<f64>>) -> Result<usize> {
    let columns = history.values().next().map_or(0, Vec::len);
    if history
        .values()
        .any(|row| row.len() != columns || row.iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "forecast innovations require finite aligned columns".into(),
        ));
    }
    Ok(columns)
}

pub(crate) fn residual_dependence(
    borrower: &BTreeMap<i32, Vec<f64>>,
    macro_errors: &BTreeMap<i32, Vec<f64>>,
) -> Result<ResidualDependence> {
    let k = width(borrower)?;
    let m = width(macro_errors)?;
    check_workspace(borrower.len().min(macro_errors.len()).saturating_mul(12))?;
    let aligned: Vec<_> = borrower
        .iter()
        .filter_map(|(date, residual)| macro_errors.get(date).map(|shock| (residual, shock)))
        .collect();
    let mut result = ResidualDependence {
        n_obs: aligned.len(),
        pairs: 0,
        max_absolute_correlation: None,
    };
    if aligned.len() >= 2 {
        for i in 0..k {
            let x: Vec<_> = aligned.iter().map(|(residual, _)| residual[i]).collect();
            for j in 0..m {
                let y: Vec<_> = aligned.iter().map(|(_, shock)| shock[j]).collect();
                if let Some(r) = correlation(&x, &y)? {
                    result.pairs += 1;
                    result.max_absolute_correlation =
                        Some(result.max_absolute_correlation.unwrap_or(0.0).max(r.abs()));
                }
            }
        }
    }
    Ok(result)
}

// A path is shared by all target recursions. Each innovation row uses the
// same simulated historical quarter for every issuer and measure.
#[derive(Debug, PartialEq)]
pub(crate) struct ForecastDraw {
    pub(crate) macro_path: Vec<f64>,
    pub(crate) innovations: Vec<Vec<f64>>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct ForecastPaths {
    pub(crate) blocks: usize,
    pub(crate) draws: Vec<ForecastDraw>,
}

struct Blocks {
    starts: Vec<usize>,
    innovations: Vec<Vec<f64>>,
}

impl Blocks {
    fn new(residuals: &BTreeMap<i32, Vec<f64>>, columns: usize) -> Result<Self> {
        let dates: Vec<_> = residuals.keys().copied().collect();
        // Unique sorted integer dates are contiguous exactly when their span
        // equals the number of steps. Never join across a missing quarter.
        let mut starts = Vec::new();
        let mut used = vec![false; dates.len()];
        for (i, window) in dates.windows(BLOCK).enumerate() {
            if window[0].abs_diff(window[BLOCK - 1]) as usize == BLOCK - 1 {
                starts.push(i);
                used[i..i + BLOCK].fill(true);
            }
        }
        if starts.is_empty() {
            return Err(Error::Validation(
                "no contiguous four-quarter joint residual block".into(),
            ));
        }
        // Centre on the union of supported dates. Each date contributes once
        // even when it belongs to several overlapping blocks.
        let mut rows: Vec<_> = residuals
            .values()
            .zip(used)
            .map(|(row, keep)| if keep { row.clone() } else { Vec::new() })
            .collect();
        let mut sample = Vec::with_capacity(rows.len());
        for j in 0..columns {
            sample.clear();
            sample.extend(rows.iter().filter_map(|row| row.get(j).copied()));
            let center = mean(&sample)?
                .ok_or_else(|| Error::Validation("empty forecast residual sample".into()))?;
            for value in rows.iter_mut().filter_map(|row| row.get_mut(j)) {
                *value -= center;
                if !value.is_finite() {
                    return Err(Error::Computation(
                        "centred borrower innovation overflowed".into(),
                    ));
                }
            }
        }
        Ok(Self {
            starts,
            innovations: rows,
        })
    }
}

// A pivoted factor can assign different normal shocks to the same path when
// nearly tied conditional variances switch pivot order across hosts. Use the
// unique symmetric root of the correlation matrix, then restore driver units.
// Scaling first also keeps the numerical rank independent of the chosen units.
fn path_factor(covariance: &[f64], n: usize) -> Result<DMatrix<f64>> {
    let correlation = normalized_covariance(covariance, n)?;
    let scales: Vec<_> = (0..n).map(|i| covariance[i * n + i].sqrt()).collect();
    let (values, vectors) = symmetric_eigen(&correlation, n, f64::EPSILON, 1000).map_err(|e| {
        Error::Computation(format!("forecast covariance decomposition failed: {e}"))
    })?;
    // PSD was validated above. Discard roundoff on either side of a zero
    // eigenvalue before the square root can magnify it into a spurious shock.
    let tolerance = f64::EPSILON * n as f64 * values.iter().copied().fold(0., f64::max);
    let axes = DMatrix::from_row_slice(n, n, &vectors);
    let mut weighted = axes.clone();
    for (mut axis, value) in weighted.column_iter_mut().zip(values) {
        axis.scale_mut(if value > tolerance { value.sqrt() } else { 0. });
    }
    let mut factor = weighted * axes.transpose();
    for (i, scale) in scales.into_iter().enumerate() {
        if scale == 0. {
            // Hard restrictions are exact, including when the eigensolver
            // introduces roundoff in the corresponding row or column.
            factor.row_mut(i).fill(0.);
            factor.column_mut(i).fill(0.);
        } else {
            factor.row_mut(i).scale_mut(scale);
        }
    }
    Ok(factor)
}

// The macro mean and row-major covariance cover the full stacked path.
// The caller propagates every intervening step through fitted borrower
// equations, then calls summarize on aligned target values.
pub(crate) fn sample_paths(
    mean: &[f64],
    covariance: &[f64],
    residuals: &BTreeMap<i32, Vec<f64>>,
    steps: usize,
    spec: &SimulationSpec,
) -> Result<ForecastPaths> {
    spec.validate()?;
    let columns = width(residuals)?;
    let n = mean.len();
    if columns == 0
        || steps == 0
        || mean.iter().any(|v| !v.is_finite())
        || n.checked_mul(n) != Some(covariance.len())
    {
        return Err(Error::Validation(
            "joint forecast simulation requires valid path moments and borrower innovations".into(),
        ));
    }
    let per_path = steps
        .saturating_mul(columns.saturating_add(6))
        .saturating_add(n)
        .saturating_add(16);
    check_workspace(
        per_path
            .saturating_mul(spec.replications)
            .saturating_add(residuals.len().saturating_mul(columns.saturating_add(10)))
            .saturating_add(covariance.len().saturating_mul(12)),
    )?;
    let blocks = Blocks::new(residuals, columns)?;
    let factor = path_factor(covariance, n)?;
    let mut normal = Pcg64Rng::new(u64::from(spec.seed), 0);
    let mut dates = Pcg64Rng::new(u64::from(spec.seed), 1);
    // Preserve the same number of independent shocks even when the rank changes.
    let mut shocks = DVector::zeros(n);
    let mut draws = Vec::with_capacity(spec.replications);
    for _ in 0..spec.replications {
        for z in &mut shocks {
            *z = normal.normal(0., 1.)?;
        }
        let mut draw = ForecastDraw {
            macro_path: vec![0.; n],
            innovations: Vec::with_capacity(steps),
        };
        factor.mul_to(
            &shocks,
            &mut DVectorViewMut::from_slice(&mut draw.macro_path, n),
        );
        for (value, expected) in draw.macro_path.iter_mut().zip(mean) {
            *value += expected;
            if !value.is_finite() {
                return Err(Error::Computation("simulated macro path overflowed".into()));
            }
        }
        while draw.innovations.len() < steps {
            let i = blocks.starts[dates.index(blocks.starts.len())];
            let length = (steps - draw.innovations.len()).min(BLOCK);
            draw.innovations
                .extend_from_slice(&blocks.innovations[i..i + length]);
        }
        draws.push(draw);
    }
    Ok(ForecastPaths {
        blocks: blocks.starts.len(),
        draws,
    })
}

pub(crate) fn summarize(
    values: &[Result<f64>],
    blocks: usize,
    spec: &SimulationSpec,
) -> Result<Summary> {
    spec.validate()?;
    if values.len() != spec.replications || blocks == 0 {
        return Err(Error::Validation(
            "simulation needs a supported residual history and one result per draw".into(),
        ));
    }
    let mut result = Summary {
        diagnostics: PredictiveDistribution {
            seed: Some(spec.seed),
            replications: spec.replications,
            blocks,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut sample = Vec::with_capacity(spec.replications);
    for value in values {
        let failure = match value {
            Ok(v) if v.is_finite() => {
                sample.push(*v);
                continue;
            }
            Ok(_) => "nonfinite simulated target".to_owned(),
            Err(e) => e.to_string(),
        };
        *result.diagnostics.failures.entry(failure).or_default() += 1;
    }
    result.diagnostics.successful = sample.len();
    if !result.diagnostics.failures.is_empty() {
        return Ok(result);
    }
    if spec.retain_draws {
        result.diagnostics.draws = Some(sample.clone());
    }
    sample.sort_unstable_by(f64::total_cmp);
    result.p10 = quantile_sorted(&sample, 0.1)?;
    result.p50 = quantile_sorted(&sample, 0.5)?;
    result.p90 = quantile_sorted(&sample, 0.9)?;
    result.diagnostics.negative_frequency =
        Some(sample.partition_point(|v| *v < 0.) as f64 / sample.len() as f64);
    Ok(result)
}

/// Inputs for fixed-parameter Monte Carlo ARDL path simulation driven by Gaussian macro paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlSimulationSpec {
    /// Frozen ARDL equation providing outcome/driver lag structure, coefficients and residual history.
    pub fit: ArdlFit,
    /// Released outcome history paired as `(period, value)` through the last known quarter.
    pub history: Vec<(i32, f64)>,
    /// Historical driver rows paired as `(period, values)` in `fit.spec.names` order strictly before `path.first`.
    #[serde(default)]
    pub drivers: Vec<(i32, Vec<f64>)>,
    /// Joint Gaussian macro driver path covering pending and future quarters through `end`.
    pub path: MacroPath,
    /// Inclusive final simulated fiscal quarter ordinal strictly after the last observed outcome.
    pub end: i32,
    /// Optional historical VAR macro innovations paired as `(period, values)` for dependence diagnostics.
    #[serde(default)]
    pub macro_innovations: Option<Vec<(i32, Vec<f64>)>>,
    /// RNG seed, replication count and draw retention options.
    pub simulation: SimulationSpec,
}

/// Simulated quantile summary and draw diagnostics for one forecast quarter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlSimulationStep {
    /// Fiscal quarter ordinal shared by all paths at this step.
    pub period: i32,
    /// Simulated 10th percentile in target units, absent if any replication failed.
    pub p10: Option<f64>,
    /// Simulated 50th percentile in target units, absent if any replication failed.
    pub p50: Option<f64>,
    /// Simulated 90th percentile in target units, absent if any replication failed.
    pub p90: Option<f64>,
    /// Sampling failure tallies, negative outcome share, seed and optional retained draws.
    pub distribution: PredictiveDistribution,
}

/// Chronological ARDL predictive distributions and optional innovation correlation summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlSimulation {
    /// Simulated summaries for each forecast quarter after the last released outcome through `end`.
    pub steps: Vec<ArdlSimulationStep>,
    /// Contemporaneous dependence of fitted ARDL residuals and macro innovations.
    /// Absent when the caller omitted the macro innovation history.
    pub residual_dependence: Option<ResidualDependence>,
}

fn simulation_workspace_elements(spec: &ArdlSimulationSpec, driver_cols: usize) -> usize {
    let macro_innovation_elements = spec.macro_innovations.as_ref().map_or(0, |rows| {
        rows.iter().fold(0usize, |acc, (_, row)| {
            acc.saturating_add(row.len().saturating_add(2))
        })
    });
    spec.history
        .len()
        .saturating_add(
            spec.drivers
                .len()
                .saturating_mul(driver_cols.saturating_add(2)),
        )
        .saturating_add(spec.fit.residuals.len().saturating_mul(2))
        .saturating_add(macro_innovation_elements)
}

/// Simulate predictive ARDL paths combining Gaussian macro scenario draws and block-bootstrapped outcome innovations.
///
/// Sample from every contiguous four-quarter residual window. Gaps may
/// separate windows. Center residuals over the union of supported dates,
/// counting each date once even if it belongs to several windows. Macro and
/// outcome innovations use independent streams with the fitted coefficients fixed.
///
/// # Arguments
///
/// * `spec` - [`crate::ArdlSimulationSpec`] combines a frozen equation with dated
///   outcomes in target units, driver history before `path.first` in fitted column
///   order and a Gaussian macro path matched by name. Set `end` on the path after the
///   latest outcome. Request at least two replications and choose a seed for paired
///   comparisons. Optional historical macro innovations inform the dependence
///   diagnostic only.
///
/// # Returns
///
/// Quarterly predictive percentiles and diagnostics from the first pending
/// outcome through `end`. A failed recursion counts against every step and
/// suppresses the simulated percentiles and negative frequencies. Review
/// `distribution.failures` before using retained draws for paired comparisons.
///
/// # Errors
///
/// Rejects invalid fits, missing or non-covering macro paths, duplicate dates, nonfinite
/// entries, no contiguous four-quarter residual block, invalid covariances or excessive workspace.
///
/// # References
///
/// Künsch (1989), [The Jackknife and the Bootstrap for General Stationary Observations](https://doi.org/10.1214/aos/1176347265),
/// motivates resampling dependent observations in blocks. The four-quarter
/// length and gap-aware centering here apply specifically to outcome residuals.
pub fn simulate_ardl(spec: &ArdlSimulationSpec) -> Result<ArdlSimulation> {
    spec.fit.spec.validate()?;
    spec.simulation.validate()?;
    check_names(&spec.path.names, false)?;
    let macro_width = spec.path.names.len();
    let cols: Vec<usize> = spec
        .fit
        .spec
        .names
        .iter()
        .map(|name| {
            spec.path
                .names
                .iter()
                .position(|col| col == name)
                .ok_or_else(|| {
                    Error::Validation("Macro path does not cover every fitted ARDL driver".into())
                })
        })
        .collect::<Result<_>>()?;
    check_workspace(simulation_workspace_elements(spec, cols.len()))?;
    let mut y = BTreeMap::new();
    for &(period, value) in &spec.history {
        if !value.is_finite() {
            return Err(Error::Validation(
                "ARDL simulation history must be finite".into(),
            ));
        }
        if y.insert(period, value).is_some() {
            return Err(Error::Validation(
                "Duplicate quarter in ARDL simulation history".into(),
            ));
        }
    }
    let (&last_y, _) = y
        .last_key_value()
        .ok_or_else(|| Error::Validation("Missing outcome history for simulation".into()))?;
    let steps = usize::try_from(i64::from(spec.end) - i64::from(last_y))
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            Error::Validation("Simulation end must follow the last observed outcome".into())
        })?;
    if !spec.path.mean.len().is_multiple_of(macro_width)
        || spec.path.mean.is_empty()
        || spec.path.mean.len().checked_mul(spec.path.mean.len())
            != Some(spec.path.covariance.len())
    {
        return Err(Error::Validation(
            "Invalid macro path mean or covariance dimensions".into(),
        ));
    }
    let path_quarters = spec.path.mean.len() / macro_width;
    let path_last = i64::from(spec.path.first) + path_quarters as i64 - 1;
    if spec.end < spec.path.first || i64::from(spec.end) > path_last {
        return Err(Error::Validation(
            "Macro path must cover from path.first through simulation end".into(),
        ));
    }
    let mut hist_drivers = BTreeMap::new();
    for (period, row) in &spec.drivers {
        if *period >= spec.path.first {
            return Err(Error::Validation(
                "Historical ARDL driver rows must precede path.first".into(),
            ));
        }
        if row.len() != cols.len() || row.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "Historical ARDL driver rows must match fit names and be finite".into(),
            ));
        }
        if hist_drivers.insert(*period, row.clone()).is_some() {
            return Err(Error::Validation(
                "Duplicate historical driver period".into(),
            ));
        }
    }
    if spec.fit.residuals.windows(2).any(|w| w[0].0 >= w[1].0) {
        return Err(Error::Validation(
            "ARDL residuals must be strictly increasing by fiscal quarter".into(),
        ));
    }
    let residuals: BTreeMap<i32, Vec<f64>> = spec
        .fit
        .residuals
        .iter()
        .map(|&(t, r)| (t, vec![r]))
        .collect();
    let residual_dependence = spec
        .macro_innovations
        .as_ref()
        .map(|rows| {
            let mut macro_map = BTreeMap::new();
            for (period, row) in rows {
                if macro_map.insert(*period, row.clone()).is_some() {
                    return Err(Error::Validation(
                        "Duplicate macro innovation period".into(),
                    ));
                }
            }
            residual_dependence(&residuals, &macro_map)
        })
        .transpose()?;
    let paths = sample_paths(
        &spec.path.mean,
        &spec.path.covariance,
        &residuals,
        steps,
        &spec.simulation,
    )?;
    let mut recursion = Recursion::new(&spec.fit, &y, spec.end)?;
    let mut outputs: Vec<Vec<Result<f64>>> = (0..steps)
        .map(|_| Vec::with_capacity(spec.simulation.replications))
        .collect();
    for draw in &paths.draws {
        let macro_path = &draw.macro_path;
        let path_result = recursion.run(
            |t, i| {
                if t < spec.path.first {
                    hist_drivers.get(&t).map(|row| row[i])
                } else {
                    let offset = usize::try_from(t.checked_sub(spec.path.first)?)
                        .ok()?
                        .checked_mul(macro_width)?;
                    macro_path.get(offset + cols[i]).copied()
                }
            },
            |t| {
                let row = usize::try_from(t.checked_sub(last_y + 1)?).ok()?;
                draw.innovations.get(row)?.first().copied()
            },
        );
        match path_result {
            Ok(values) => {
                for (step_out, &value) in outputs.iter_mut().zip(values) {
                    step_out.push(Ok(value));
                }
            }
            Err(err @ Error::Internal(_)) => return Err(err),
            Err(err) => {
                for step_out in &mut outputs {
                    step_out.push(Err(err.clone()));
                }
            }
        }
    }
    let mut steps_out = Vec::with_capacity(steps);
    for (offset, values) in outputs.into_iter().enumerate() {
        let summary = summarize(&values, paths.blocks, &spec.simulation)?;
        steps_out.push(ArdlSimulationStep {
            period: last_y + 1 + offset as i32,
            p10: summary.p10,
            p50: summary.p50,
            p90: summary.p90,
            distribution: summary.diagnostics,
        });
    }
    Ok(ArdlSimulation {
        steps: steps_out,
        residual_dependence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::stats::variance;

    fn spec(replications: usize) -> SimulationSpec {
        SimulationSpec {
            seed: 20261214,
            replications,
            retain_draws: false,
        }
    }

    fn constant() -> BTreeMap<i32, Vec<f64>> {
        (1..=4).map(|i| (i, vec![3.])).collect()
    }

    #[test]
    fn nearly_tied_variances_keep_the_same_seeded_shocks() {
        let tied = [1., 0.7, 0.7, 1.];
        let shifted = [1., 0.7, 0.7, 1. + f64::EPSILON];
        let paths = |cov: &[f64]| sample_paths(&[0.; 2], cov, &constant(), 1, &spec(16)).unwrap();
        // NumPy PCG64 stream zero and the analytic symmetric square root
        // with eigenvalues sqrt(1.7) and sqrt(0.3). One ULP of input
        // variance leaves each of the 16 draws inside the 1e-12 budget.
        let draws = [
            [0.6547340924044385, 0.3774492927938078],
            [-1.211366349247626, -0.5146046766020812],
            [-0.189760600673002, 0.4694454282267277],
            [-2.1310146335147264, -2.5339348375817545],
            [-0.18307925825192825, 0.2764781135923411],
            [0.24099628743780988, 1.1147783421469672],
            [-0.3172575306822355, 0.4638777495212568],
            [0.7679059533520435, -0.916901388786177],
            [0.5902113109682218, 0.3745316181751875],
            [0.044143751794608534, -0.1826726433761642],
            [1.2712910261016228, 1.2445467933805519],
            [0.4500850305135871, -0.4937865444433176],
            [-0.661843370796403, -1.754100328571681],
            [-0.07580587133669192, -0.565739178824526],
            [0.40540761248724877, 0.11466602427463649],
            [0.12601788933146046, 0.4690837265340497],
        ];
        for covariance in [tied, shifted] {
            let result = paths(&covariance);
            assert_eq!(result.draws.len(), draws.len());
            for (row, expected) in result.draws.iter().zip(draws) {
                assert_eq!(row.macro_path.len(), 2);
                for (actual, target) in row.macro_path.iter().zip(expected) {
                    assert!((actual - target).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn principal_root_respects_singular_correlations_and_driver_units() {
        let covariance = [1., 0., -2., 0., 0., 0., -2., 0., 4.];
        let factor = path_factor(&covariance, 3).unwrap();
        // Analytic rank-one correlation root with scales [1,0,2].
        // nalgebra iterates the resulting matrix in column-major order.
        let expected = [
            0.7071067811865475,
            0.0,
            -std::f64::consts::SQRT_2,
            0.0,
            0.0,
            0.0,
            -0.7071067811865475,
            0.0,
            std::f64::consts::SQRT_2,
        ];
        assert_eq!(factor.shape(), (3, 3));
        for (a, b) in factor.iter().zip(expected) {
            assert!((a - b).abs() < 1e-12);
        }
        // Independent NumPy PCG64 and Box-Muller on stream zero, seed 20261214.
        let paths = sample_paths(&[0., 3., 0.], &covariance, &constant(), 1, &spec(8)).unwrap();
        assert_eq!(paths.draws.len(), 8);
        for (draw, expected) in paths.draws.iter().zip([
            [1.3766539181506818, 3.0, -2.7533078363013637],
            [-0.5196177393345693, 3.0, 1.0392354786691387],
            [-0.7335614698129401, 3.0, 1.4671229396258803],
            [-0.6096905763614732, 3.0, 1.2193811527229463],
            [-1.511599069147287, 3.0, 3.023198138294574],
            [-1.250322536541969, 3.0, 2.500645073083938],
            [-0.5906202067775029, 3.0, 1.1812404135550059],
            [1.2860557030575206, 3.0, -2.572111406115041],
        ]) {
            assert_eq!(draw.macro_path.len(), 3);
            assert_eq!(draw.macro_path[1], 3.);
            for (value, target) in draw.macro_path.iter().zip(expected) {
                assert!((value - target).abs() < 1e-12);
            }
        }
        let mixed = path_factor(&[1e-22, 0., 0., 1e22], 2).unwrap();
        assert!((mixed[(0, 0)] - 1e-11).abs() < 1e-23);
        assert!((mixed[(1, 1)] - 1e11).abs() < 0.1);
    }

    #[test]
    fn aligned_blocks_preserve_hard_axes_dates_and_intermediate_steps() {
        let mut history: BTreeMap<_, _> = (0..=3)
            .chain(8..=11)
            .map(|date| {
                let v = f64::from(date);
                (date, vec![v, 5. - 2. * v])
            })
            .collect();
        // An isolated release never enters the block population or centring.
        history.insert(99, vec![1e20, -1e20]);
        let covariance = [4., 0., 0., 0.];
        let base = sample_paths(&[2., 7.], &covariance, &history, 7, &spec(32)).unwrap();
        let stress = sample_paths(&[3., 9.], &covariance, &history, 7, &spec(32)).unwrap();
        assert_eq!(base.blocks, 2);
        assert_eq!(
            base,
            sample_paths(&[2., 7.], &covariance, &history, 7, &spec(32)).unwrap()
        );
        // PCG64 stream one picks the independent four-quarter blocks.
        // The supported history is centred on [5.5,-6] before sampling.
        let blocks = [
            [[-5.5, 11.], [-4.5, 9.], [-3.5, 7.], [-2.5, 5.]],
            [[2.5, -5.], [3.5, -7.], [4.5, -9.], [5.5, -11.]],
        ];
        let scenarios = [
            ([0, 8], 3.2978989838504877, 4.297898983850487),
            ([8, 0], -0.5958662996350226, 0.4041337003649774),
            ([0, 0], 1.0109684304062405, 2.0109684304062405),
            ([8, 0], -0.8422246369327393, 0.1577753630672607),
            ([8, 0], 1.232600521954864, 2.232600521954864),
            ([0, 8], 1.4445312013009741, 2.444531201300974),
            ([8, 8], 0.6863011964047643, 1.6863011964047643),
            ([0, 0], 4.9617490053220425, 5.9617490053220425),
            ([0, 0], 3.1336994930194852, 4.133699493019485),
            ([8, 8], 2.307861377036574, 3.307861377036574),
            ([0, 8], 3.978387590309267, 4.978387590309267),
            ([0, 0], 3.6897483121623544, 4.689748312162354),
            ([8, 0], 2.141235015443241, 3.141235015443241),
            ([8, 0], 2.4024491550386875, 3.4024491550386875),
            ([8, 8], 2.929697358581977, 3.929697358581977),
            ([0, 0], 1.8300724450244992, 2.8300724450244994),
            ([0, 0], 4.824474748055443, 5.824474748055443),
            ([0, 8], -0.6167175430884728, 0.3832824569115272),
            ([0, 8], -0.21961240418683214, 0.7803875958131679),
            ([0, 8], -2.3590765022766327, -1.3590765022766327),
            ([8, 8], 0.052819881752722564, 1.0528198817527226),
            ([8, 8], 4.33748415368635, 5.33748415368635),
            ([0, 8], 1.4212132827230282, 2.421213282723028),
            ([8, 0], 1.7261011590003226, 2.7261011590003226),
            ([0, 8], 0.36786810447018703, 1.367868104470187),
            ([8, 8], 2.907472894872514, 3.907472894872514),
            ([0, 0], 7.814236947145179, 8.81423694714518),
            ([0, 8], 1.106641338859019, 2.106641338859019),
            ([8, 0], -0.8809068415208112, 0.11909315847918878),
            ([0, 8], 4.374127054428232, 5.374127054428232),
            ([0, 8], 2.1868410129806914, 3.1868410129806914),
            ([0, 8], 2.59101399784425, 3.59101399784425),
        ];
        assert_eq!(base.draws.len(), 32);
        assert_eq!(stress.draws.len(), 32);
        for ((a, b), (starts, base_level, stress_level)) in
            base.draws.iter().zip(&stress.draws).zip(scenarios)
        {
            assert_eq!(a.innovations.len(), 7);
            assert_eq!(a.innovations, b.innovations);
            assert_eq!(a.macro_path[1], 7.);
            assert_eq!(b.macro_path[1], 9.);
            assert!((a.macro_path[0] - base_level).abs() < 1e-12);
            assert!((b.macro_path[0] - stress_level).abs() < 1e-12);
            for (chunk, start) in a.innovations.chunks(BLOCK).zip(starts) {
                let control = if start == 0 { blocks[0] } else { blocks[1] };
                for (row, expected) in chunk.iter().zip(control) {
                    assert_eq!(*row, expected);
                }
            }
        }
    }

    #[test]
    fn deterministic_paths_and_strict_negativity_use_r7_and_preserve_draw_order() {
        let mut settings = spec(5);
        settings.retain_draws = true;
        let paths = sample_paths(&[1.], &[0.], &constant(), 1, &settings).unwrap();
        assert_eq!(paths.blocks, 1);
        for draw in &paths.draws {
            assert_eq!(draw.macro_path, [1.]);
            assert_eq!(draw.innovations, [vec![0.]]);
        }
        let y = [0., -2., 1., -1., 2.];
        let report = summarize(&y.map(Ok), paths.blocks, &settings).unwrap();
        assert_eq!(report.p10, Some(-1.6));
        assert_eq!(report.p50, Some(0.));
        assert_eq!(report.p90, Some(1.6));
        assert_eq!(report.diagnostics.negative_frequency, Some(0.4));
        assert_eq!(report.diagnostics.successful, 5);
        assert_eq!(report.diagnostics.draws, Some(y.to_vec()));
        let point = summarize(&[0.; 5].map(Ok), paths.blocks, &spec(5)).unwrap();
        assert_eq!(point.p10, point.p90);
        assert_eq!(point.diagnostics.negative_frequency, Some(0.));
        assert!(point.diagnostics.draws.is_none());
    }

    #[test]
    fn no_replacements_or_conditional_summaries_for_failed_draws() {
        let failed = || Err(Error::Validation("unavailable projection".into()));
        let values = [Ok(2.), failed(), Ok(f64::INFINITY), Ok(-1.), failed()];
        let report = summarize(&values, 1, &spec(5)).unwrap();
        assert_eq!(report.diagnostics.successful, 2);
        assert_eq!(report.diagnostics.failures.len(), 2);
        assert_eq!(report.diagnostics.failures.values().sum::<usize>(), 3);
        assert!(report.p10.is_none() && report.p50.is_none() && report.p90.is_none());
        assert!(report.diagnostics.negative_frequency.is_none());
        assert!(summarize(&values, 1, &spec(4)).is_err());
    }

    #[test]
    fn invalid_covariances_gapped_support_and_excessive_dimensions_fail_before_drawing() {
        let mut history = constant();
        assert!(sample_paths(&[0.; 2], &[1., 2., 2., 1.], &history, 1, &spec(12)).is_err());
        assert!(sample_paths(&[0.; 2], &[1., 1., 0., 1.], &history, 1, &spec(12)).is_err());
        assert!(sample_paths(&[], &[], &history, usize::MAX, &spec(12)).is_err());
        assert!(sample_paths(&[], &[], &history, 1, &spec(usize::MAX)).is_err());
        assert!(sample_paths(&[], &[], &history, 1, &spec(1)).is_err());
        history.remove(&2);
        history.insert(6, vec![3.]);
        assert!(sample_paths(&[], &[], &history, 1, &spec(12)).is_err());
        history.insert(2, vec![1., 2.]);
        assert!(sample_paths(&[], &[], &history, 1, &spec(12)).is_err());
        history.insert(2, vec![f64::NAN]);
        assert!(sample_paths(&[], &[], &history, 1, &spec(12)).is_err());
    }

    #[test]
    fn independence_diagnostic_matches_exact_dates_and_excludes_constant_pairs() {
        let loan: BTreeMap<_, _> = (0..8).map(|t| (t, vec![f64::from(t), 1.])).collect();
        let shocks: BTreeMap<_, _> = (4..12).map(|t| (t, vec![-f64::from(t)])).collect();
        let test = residual_dependence(&loan, &shocks).unwrap();
        assert_eq!((test.n_obs, test.pairs), (4, 1));
        assert_eq!(test.max_absolute_correlation, Some(1.));
        assert_eq!(
            residual_dependence(&constant(), &shocks)
                .unwrap()
                .max_absolute_correlation,
            None
        );
    }

    #[test]
    fn gaussian_predictive_variance_and_repeated_coverage_reject_narrow_control() {
        // If X~N(0,4), Y=.5X+e with independent e~N(0,1), the
        // borrower .5X+Y has variance 5. Each run independently simulates
        // the forecast and an independent batch of realized observations.
        const RUNS: usize = 120;
        const DRAWS: usize = 399;
        const ACTUALS: usize = 250;
        // Five Monte Carlo standard errors from both sampling stages, plus
        // one order-statistic spacing for the finite R-7 interpolation.
        // Orthogonal training design, with a separate residual contrast.
        // The fitted equation loads 0.5 and 1 on the two macro drivers.
        let fit = crate::ardl(
            &[
                -1., -1., -1., 1., 1., -1., 1., 1., -1., -1., -1., 1., 1., -1., 1., 1.,
            ],
            &[
                Some(-2.5),
                Some(-0.5),
                Some(-1.5),
                Some(0.5),
                Some(-0.5),
                Some(1.5),
                Some(0.5),
                Some(2.5),
            ],
            &[0, 1, 2, 3, 4, 5, 6, 7],
            &crate::ArdlSpec {
                names: vec!["x".into(), "y".into()],
                orders: vec![crate::ArdlOrder { p: 0, q: 0 }],
                seasonal: false,
                start: None,
            },
        )
        .unwrap();
        let history = BTreeMap::from([(7, 2.5)]);
        let mut forecast = Recursion::new(&fit, &history, 8).unwrap();
        let mut outcomes = Pcg64Rng::new(962044, 4);
        let mut lower = 0;
        let mut covered = 0;
        let mut narrow = 0;
        let mut samples = Vec::with_capacity(RUNS * DRAWS);
        for i in 0..RUNS {
            let mut settings = spec(DRAWS);
            settings.seed += i as u32;
            let mut projection = |covariance: &[f64]| {
                let paths = sample_paths(&[0., 0.], covariance, &constant(), 2, &settings).unwrap();
                let values: Vec<_> = paths
                    .draws
                    .iter()
                    .map(|draw| {
                        let path = forecast.run(
                            |_, j| Some(draw.macro_path[j]),
                            |_| Some(draw.innovations[1][0]),
                        )?;
                        Ok(path[0])
                    })
                    .collect();
                let report = summarize(&values, paths.blocks, &settings).unwrap();
                (report, values)
            };
            let (report, values) = projection(&[4., 2., 2., 2.]);
            samples.extend(values.into_iter().map(Result::unwrap));
            let (control, _) = projection(&[1., 0.5, 0.5, 0.5]);
            let (lo, hi) = (report.p10.unwrap(), report.p90.unwrap());
            let short = control.p10.unwrap()..=control.p90.unwrap();
            for _ in 0..ACTUALS {
                let actual = outcomes.normal(0., 2.23606797749979).unwrap();
                lower += usize::from(actual < lo);
                covered += usize::from((lo..=hi).contains(&actual));
                narrow += usize::from(short.contains(&actual));
            }
        }
        let estimated = variance(&samples).unwrap().unwrap();
        let rate = |n: usize| n as f64 / (RUNS * ACTUALS) as f64;
        let (tail, coverage, control) = (rate(lower), rate(covered), rate(narrow));
        eprintln!(
            "Gaussian variance {estimated:.6} (target 5), P10 error {:+.6}, coverage error {:+.6}, narrow coverage {control:.6}",
            tail - 0.1,
            coverage - 0.8
        );
        assert!((estimated - 5.).abs() < 0.16157809031753487);
        assert!((tail - 0.1).abs() < 0.01354502065199552);
        assert!((coverage - 0.8).abs() < 0.01722669420266069);
        assert!(control < 0.7827733057973394);
    }

    #[test]
    fn rejects_overlapping_drivers_and_oversized_macro_innovations() {
        let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let y = [0.1, 0.4, 0.2, 0.7, 0.3, 0.9, 0.6, 1.2].map(Some);
        let fit = crate::ardl(
            &x,
            &y,
            &[0, 1, 2, 3, 4, 5, 6, 7],
            &crate::ArdlSpec {
                names: vec!["x".into()],
                orders: vec![crate::ArdlOrder { p: 0, q: 0 }],
                seasonal: false,
                start: None,
            },
        )
        .unwrap();
        let path = crate::conditional_var(&crate::ConditionalVarSpec {
            names: vec!["x".into()],
            history: (0..=7)
                .map(|t| (t, vec![f64::from((t * 3 + 1) % 7)]))
                .collect(),
            initial: None,
            current: 7,
            end: 8,
            max_lags: 1,
            scenarios: vec![],
        })
        .unwrap()
        .paths
        .into_iter()
        .next()
        .unwrap();
        let base = ArdlSimulationSpec {
            fit,
            history: vec![(7, 1.2)],
            drivers: vec![(path.first, vec![0.5])],
            path,
            end: 8,
            simulation: spec(8),
            macro_innovations: None,
        };
        let err = simulate_ardl(&base).unwrap_err();
        assert!(
            matches!(err, Error::Validation(ref msg) if msg.contains("path.first")),
            "{err}"
        );

        let mut with_innovations = base;
        with_innovations.drivers.clear();
        let baseline_work = simulation_workspace_elements(&with_innovations, 1);
        with_innovations.macro_innovations =
            Some(vec![(1, vec![0.1, 0.2, 0.3]), (2, vec![0.4, 0.5])]);
        assert_eq!(
            simulation_workspace_elements(&with_innovations, 1) - baseline_work,
            9
        );
    }
}
