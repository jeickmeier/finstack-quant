//! Direct conditional quantiles and fixed-parameter predictive path simulation.
//! The caller freezes the training dates, horizon and slot before fitting.

use crate::{ArdlFit, MacroPath, check_names, check_workspace, forecast::ardl::Recursion};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{symmetric_eigen, validate_covariance_matrix},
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
    #[cfg(test)]
    pub(crate) block_starts: Vec<i32>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct ForecastPaths {
    pub(crate) blocks: usize,
    pub(crate) draws: Vec<ForecastDraw>,
}

struct Blocks {
    starts: Vec<usize>,
    #[cfg(test)]
    dates: Vec<i32>,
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
                    return Err(Error::Internal(
                        "centred borrower innovation overflowed".into(),
                    ));
                }
            }
        }
        Ok(Self {
            starts,
            #[cfg(test)]
            dates,
            innovations: rows,
        })
    }
}

// A pivoted factor can assign different normal shocks to the same path when
// nearly tied conditional variances switch pivot order across hosts. Use the
// unique symmetric root of the correlation matrix, then restore driver units.
// Scaling first also keeps the numerical rank independent of the chosen units.
fn path_factor(covariance: &[f64], n: usize) -> Result<DMatrix<f64>> {
    validate_covariance_matrix(covariance, n)?;
    let scales: Vec<_> = (0..n).map(|i| covariance[i * n + i].sqrt()).collect();
    let mut correlation = vec![0.; covariance.len()];
    for (i, &scale) in scales.iter().enumerate() {
        if scale == 0. {
            continue;
        }
        correlation[i * n + i] = 1.;
        for (j, &other) in scales[..i].iter().enumerate() {
            if other > 0. {
                let rho = (covariance[i * n + j] / scale.min(other)) / scale.max(other);
                correlation[i * n + j] = rho;
                correlation[j * n + i] = rho;
            }
        }
    }
    let (values, vectors) = symmetric_eigen(&correlation, n)
        .map_err(|e| Error::Internal(format!("forecast covariance decomposition failed: {e}")))?;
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
            #[cfg(test)]
            block_starts: Vec::with_capacity(steps.div_ceil(BLOCK)),
        };
        factor.mul_to(
            &shocks,
            &mut DVectorViewMut::from_slice(&mut draw.macro_path, n),
        );
        for (value, expected) in draw.macro_path.iter_mut().zip(mean) {
            *value += expected;
            if !value.is_finite() {
                return Err(Error::Internal("simulated macro path overflowed".into()));
            }
        }
        while draw.innovations.len() < steps {
            let i = blocks.starts[dates.index(blocks.starts.len())];
            #[cfg(test)]
            draw.block_starts.push(blocks.dates[i]);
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
    /// Simulated fiscal quarter ordinal.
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
    /// Contemporaneous residual dependence between fitted ARDL residuals and supplied macro innovations.
    pub residual_dependence: Option<ResidualDependence>,
}

/// Simulate predictive ARDL paths combining Gaussian macro scenario draws and block-bootstrapped outcome innovations.
///
/// # Arguments
///
/// * `spec` - Frozen ARDL fit, outcome history, pre-scenario driver rows, joint
///   macro path covering pending and forecast quarters through `end`, optional
///   macro innovations for residual independence diagnostics and simulation settings.
///
/// # Errors
///
/// Rejects invalid fits, missing or non-covering macro paths, duplicate dates, nonfinite
/// entries, gapped four-quarter residual blocks, invalid covariances or excessive workspace.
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
    check_workspace(
        spec.history
            .len()
            .saturating_add(
                spec.drivers
                    .len()
                    .saturating_mul(cols.len().saturating_add(2)),
            )
            .saturating_add(spec.fit.residuals.len().saturating_mul(2)),
    )?;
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
            Err(err) => {
                let msg = err.to_string();
                for step_out in &mut outputs {
                    step_out.push(Err(Error::Validation(msg.clone())));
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
        for (a, b) in paths(&tied).draws.iter().zip(paths(&shifted).draws) {
            for (x, y) in a.macro_path.iter().zip(b.macro_path) {
                assert!((x - y).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn principal_root_respects_singular_correlations_and_driver_units() {
        let covariance = [1., 0., -2., 0., 0., 0., -2., 0., 4.];
        let factor = path_factor(&covariance, 3).unwrap();
        let reconstructed = &factor * factor.transpose();
        for (a, b) in reconstructed.iter().zip(covariance) {
            assert!((a - b).abs() < 1e-12);
        }
        for draw in sample_paths(&[0., 3., 0.], &covariance, &constant(), 1, &spec(8))
            .unwrap()
            .draws
        {
            assert_eq!(draw.macro_path[1], 3.);
            assert!((draw.macro_path[2] + 2. * draw.macro_path[0]).abs() < 1e-12);
        }
        let mixed = path_factor(&[1e-22, 0., 0., 1e22], 2).unwrap();
        assert!((mixed[(0, 0)] / 1e-11 - 1.).abs() < 1e-12);
        assert!((mixed[(1, 1)] / 1e11 - 1.).abs() < 1e-12);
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
        let mut saw_change = false;
        for (a, b) in base.draws.iter().zip(&stress.draws) {
            assert_eq!(a.innovations, b.innovations);
            assert_eq!(a.block_starts, b.block_starts);
            assert_eq!(a.block_starts.len(), 2);
            saw_change |= a.block_starts[0] != a.block_starts[1];
            assert_eq!(a.innovations.len(), 7);
            assert_eq!(a.macro_path[1], 7.);
            assert_eq!(b.macro_path[1], 9.);
            assert!((b.macro_path[0] - a.macro_path[0] - 1.).abs() < 1e-12);
            for (i, row) in a.innovations.iter().enumerate() {
                let first = a.block_starts[i / BLOCK];
                assert!(matches!(first, 0 | 8));
                assert_eq!(row[0], f64::from(first) + (i % BLOCK) as f64 - 5.5);
                assert_eq!(row[1], -2. * row[0]);
            }
        }
        assert!(saw_change);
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
        let bound = |p: f64| {
            5. * (p * (1. - p) * (1. / DRAWS as f64 + 1. / ACTUALS as f64) / RUNS as f64).sqrt()
                + 1. / (DRAWS + 1) as f64
        };
        let mut outcomes = Pcg64Rng::new(962044, 4);
        let mut lower = 0;
        let mut covered = 0;
        let mut narrow = 0;
        let mut samples = Vec::with_capacity(RUNS * DRAWS);
        for i in 0..RUNS {
            let mut settings = spec(DRAWS);
            settings.seed += i as u32;
            let paths =
                sample_paths(&[0., 0.], &[4., 2., 2., 2.], &constant(), 2, &settings).unwrap();
            let values: Vec<_> = paths
                .draws
                .iter()
                .map(|draw| {
                    let v = 0.5 * draw.macro_path[0] + draw.macro_path[1] + draw.innovations[1][0];
                    samples.push(v);
                    Ok(v)
                })
                .collect();
            let report = summarize(&values, paths.blocks, &settings).unwrap();
            let (lo, hi) = (report.p10.unwrap(), report.p90.unwrap());
            for _ in 0..ACTUALS {
                let actual = outcomes.normal(0., 5.0_f64.sqrt()).unwrap();
                lower += usize::from(actual < lo);
                covered += usize::from((lo..=hi).contains(&actual));
                narrow += usize::from((lo * 0.5..=hi * 0.5).contains(&actual));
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
        assert!((estimated - 5.).abs() < 5. * 5. * (2. / (samples.len() - 1) as f64).sqrt());
        assert!((tail - 0.1).abs() < bound(0.1));
        assert!((coverage - 0.8).abs() < bound(0.8));
        assert!(control < 0.8 - bound(0.8));
    }
}
