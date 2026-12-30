//! Principal components within disjoint blocks, followed by joint score dynamics.
//!
//! Block membership determines the support of each loading column. A single
//! VAR can then link the retained scores across blocks. Undo centering and
//! scaling when mapping predictions to the panel.
use super::{FactorRank, rank::invalid, select_rank};
use crate::{
    PcaSpec, VarFit, VarSpec, check_finite, check_names, check_work, check_workspace,
    normal_critical, pca,
    reduced::{center_residuals, resample_var},
    series::var::forecast_path,
    var,
};
use finstack_quant_core::{
    InputError, Result,
    math::{
        random::Pcg64Rng,
        stats::{pca::TwoPartCenter, quantile_sorted},
        summation::{neumaier_sum, scaled_dot_pairs},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Series that share a PCA eigenspace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorBlock {
    /// Distinct zero-based columns. The blocks must partition the input.
    pub columns: Vec<usize>,
    /// Positive upper bound on retained factors, at most the smaller of the
    /// block width and the number of dates minus one.
    pub cap: usize,
    /// Rule for choosing the number of factors in this block.
    pub method: FactorRank,
}

/// Predictive innovation simulation at fixed estimated loadings and dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorResampling {
    /// PCG64 seed for reproducing the sequence of sampled block starts.
    pub seed: u32,
    /// Number of complete future paths, at least two.
    pub draws: usize,
    /// Positive number of consecutive residual dates in each nonwrapping block.
    pub block_length: usize,
}

/// Joint score VAR and pointwise observation interval settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorForecast {
    /// Positive number of previous score vectors per equation. These initial
    /// dates condition the VAR and leave the forecast origin unchanged.
    pub lags: usize,
    /// Positive forecast horizon in sample periods.
    pub horizon: usize,
    /// Central interval coverage strictly between zero and one.
    pub level: f64,
    /// Joint residual block bootstrap. Omit for analytic Gaussian bands.
    pub bootstrap: Option<FactorResampling>,
}

/// Centered block principal components of a complete training panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticFactorSpec {
    /// Equally spaced finite observations, date by series, oldest first.
    pub x: Vec<Vec<f64>>,
    /// Distinct series names in column order.
    pub names: Vec<String>,
    /// Divide centered series by sample standard deviations before PCA.
    pub standardize: bool,
    /// Nonempty partition defining the order of the resulting factor axes.
    pub blocks: Vec<FactorBlock>,
    /// Optional joint dynamics and projection to the panel.
    pub forecast: Option<FactorForecast>,
}

/// Forecasts and impulse responses in latent and observed coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorPrediction {
    /// Factor VAR including innovations and recursively identified latent responses.
    pub dynamics: VarFit,
    /// Point forecasts by step then original series.
    pub mean: Vec<Vec<f64>>,
    /// Pointwise lower interval endpoints in original units.
    pub lower: Vec<Vec<f64>>,
    /// Pointwise upper interval endpoints in original units.
    pub upper: Vec<Vec<f64>>,
    /// Responses to unit orthogonal shocks from impact through H, time by series by factor.
    pub responses: Vec<Vec<Vec<f64>>>,
}

/// Retained subspaces, reconstructed common components and optional predictions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticFactorFit {
    /// Series order used by all panel quantities.
    pub names: Vec<String>,
    /// Sum of the retained block dimensions.
    pub rank: usize,
    /// Selected dimension per block, possibly zero for information and edge rules.
    pub block_ranks: Vec<usize>,
    /// Positive sample eigenvalues per block before truncation.
    pub spectra: Vec<Vec<f64>>,
    /// Retained singular values grouped by block.
    pub singular_values: Vec<f64>,
    /// One training mean per series in its original units.
    pub means: Vec<f64>,
    /// Training sample standard deviations, or one when unscaled.
    pub scales: Vec<f64>,
    /// Original-unit coefficients by series and retained factor.
    pub loadings: Vec<Vec<f64>>,
    /// Transformed projections by observation and retained factor.
    pub scores: Vec<Vec<f64>>,
    /// Reconstructed observations by date then series, including training means.
    pub common: Vec<Vec<f64>>,
    /// Original observations less reconstructed levels by date then series.
    pub residuals: Vec<Vec<f64>>,
    /// Joint score dynamics and panel predictions, absent when `forecast` was omitted.
    pub prediction: Option<FactorPrediction>,
}

fn project(center: TwoPartCenter, loading: &[f64], score: &[f64], error: f64) -> Result<f64> {
    if loading.len() != score.len() {
        return Err(InputError::DimensionMismatch.into());
    }
    // Include both parts of the center before rounding. A deviation can
    // exceed the finite range even when the reconstructed level is finite.
    let offsets = [(center.origin, 1.), (center.offset, 1.), (error, 1.)];
    let factors = loading.iter().copied().zip(score.iter().copied());
    scaled_dot_pairs(offsets.into_iter().chain(factors))
        .map_err(|e| crate::map_core_numeric("factor reconstruction", e))
}

/// Extract principal components and optionally forecast in the original series units.
///
/// # Arguments
///
/// * `spec` - [`crate::StaticFactorSpec`] supplies at least two complete chronological
///   rows with one finite column per named series. Partition every zero-based column
///   into exactly one block and choose a rank rule and cap for each. Optional
///   standardization uses sample deviations before PCA. Omit `forecast` for
///   decomposition alone or supply a joint score VAR and interval controls.
///
/// # Returns
///
/// Block ranks and score columns in block order, with loadings and
/// reconstructed levels restored to the original series order. The optional
/// prediction projects joint score dynamics back to panel units.
///
/// # Errors
///
/// Rejects missing or duplicate columns, unresolved rank, a cut through
/// tied axes, deficient dynamics, unsupported bootstrap sizes and overflow.
///
/// # References
///
/// Bai and Ng (2002), [Determining the Number of Factors in Approximate Factor Models](https://doi.org/10.1111/1468-0262.00273),
/// provide the information criteria. This implementation applies the chosen
/// criterion separately within each declared block.
///
/// # Examples
///
/// Keep one common axis for a pair of proportional series.
///
/// ```
/// use finstack_quant_econ::{FactorBlock, FactorRank, StaticFactorSpec, static_factors};
///
/// let fit = static_factors(&StaticFactorSpec {
///     x: vec![vec![-1., -2.], vec![0., 0.], vec![1., 2.]],
///     names: vec!["a".into(), "b".into()],
///     standardize: false,
///     blocks: vec![FactorBlock {
///         columns: vec![0, 1], cap: 1, method: FactorRank::Fixed { rank: 1 },
///     }],
///     forecast: None,
/// })?;
/// assert_eq!(fit.block_ranks, [1]);
/// assert_eq!(fit.common.len(), 3);
/// assert!(fit.prediction.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn static_factors(spec: &StaticFactorSpec) -> Result<StaticFactorFit> {
    let n = spec.x.len();
    let p = spec.names.len();
    if n < 2 || p == 0 || spec.x.iter().any(|row| row.len() != p) || spec.blocks.is_empty() {
        return Err(invalid(
            "static factors need a complete rectangular panel and nonempty blocks",
        ));
    }
    check_names(&spec.names, false)?;
    check_workspace(n.saturating_mul(p).saturating_mul(52))?;
    check_finite(spec.x.iter().flatten())?;
    let mut seen = vec![false; p];
    for block in &spec.blocks {
        if block.columns.is_empty()
            || block
                .columns
                .iter()
                .any(|&j| j >= p || std::mem::replace(&mut seen[j], true))
        {
            return Err(invalid("invalid or repeated factor column"));
        }
    }
    if !seen.iter().all(|b| *b) {
        return Err(invalid("factor blocks must cover every series"));
    }
    let work = spec.blocks.iter().fold(0usize, |sum, block| {
        let b = block.columns.len();
        sum.saturating_add(n.saturating_mul(b).saturating_mul(n.min(b)))
    });
    check_work(work, "block principal components")?;
    let mut result = StaticFactorFit {
        names: spec.names.clone(),
        rank: 0,
        block_ranks: vec![],
        spectra: vec![],
        singular_values: vec![],
        means: vec![0.; p],
        scales: vec![1.; p],
        loadings: vec![vec![]; p],
        scores: vec![vec![]; n],
        common: vec![vec![0.; p]; n],
        residuals: spec.x.clone(),
        prediction: None,
    };
    let mut pieces = vec![];
    let mut centers = vec![
        TwoPartCenter {
            origin: 0.,
            offset: 0.
        };
        p
    ];
    for block in &spec.blocks {
        let data: Vec<_> = spec
            .x
            .iter()
            .flat_map(|row| block.columns.iter().map(|&j| row[j]))
            .collect();
        let fit = pca(
            &data,
            &PcaSpec {
                names: block
                    .columns
                    .iter()
                    .map(|&j| spec.names[j].clone())
                    .collect(),
                standardize: spec.standardize,
                components: None,
                threshold: Some(1.),
            },
        )?;
        let r = select_rank(&fit, block.cap, block.method)?;
        result.rank += r;
        result.block_ranks.push(r);
        result.spectra.push(fit.eigenvalues);
        result
            .singular_values
            .extend_from_slice(&fit.singular_values[..r]);
        for (dst, src) in result.scores.iter_mut().zip(fit.scores) {
            dst.extend_from_slice(&src[..r])
        }
        for (i, &j) in block.columns.iter().enumerate() {
            centers[j] = TwoPartCenter {
                origin: fit.center_origins[i],
                offset: fit.center_offsets[i],
            };
            result.means[j] = fit.means[i];
            result.scales[j] = fit.scales[i];
            pieces.push((j, result.rank - r, fit.loadings[i][..r].to_vec()));
        }
    }
    check_workspace(
        n.saturating_mul(p)
            .saturating_mul(52)
            .saturating_add(p.saturating_mul(result.rank).saturating_mul(4)),
    )?;
    for (j, start, axis) in pieces {
        result.loadings[j] = vec![0.; result.rank];
        for (c, v) in axis.iter().enumerate() {
            result.loadings[j][start + c] = v * result.scales[j]
        }
        for (i, score) in result.scores.iter().enumerate() {
            let y = project(
                centers[j],
                &result.loadings[j][start..start + axis.len()],
                &score[start..start + axis.len()],
                0.,
            )?;
            result.common[i][j] = y;
            result.residuals[i][j] -= y;
        }
    }
    check_finite(
        result
            .residuals
            .iter()
            .flatten()
            .chain(result.loadings.iter().flatten()),
    )?;
    if let Some(forecast) = spec.forecast {
        result.prediction = Some(predict(&result, forecast, &centers)?)
    }
    Ok(result)
}

fn predict(
    f: &StaticFactorFit,
    s: FactorForecast,
    centers: &[TwoPartCenter],
) -> Result<FactorPrediction> {
    let z = normal_critical(s.level)?;
    let (k, p, h) = (f.rank, f.names.len(), s.horizon);
    if k == 0 || h == 0 || s.lags == 0 || s.lags >= f.scores.len() {
        return Err(invalid(
            "factor forecast needs positive rank, admissible lags and horizon",
        ));
    }
    let draws = s.bootstrap.map_or(0, |b| b.draws);
    let cells = p.saturating_mul(h);
    let n = f.scores.len();
    let design = k.saturating_mul(s.lags);
    // The panel stays live while the VAR and predictive paths are built.
    let retained = p
        .saturating_mul(n)
        .saturating_mul(16)
        .saturating_add(p.saturating_mul(k).saturating_mul(2));
    let regression = n
        .saturating_mul(design)
        .saturating_mul(16)
        .saturating_add(design.saturating_mul(design).saturating_mul(4))
        .saturating_add(n.saturating_mul(k).saturating_mul(k));
    let forecasts =
        cells.saturating_mul(draws.saturating_add(k.saturating_mul(8)).saturating_add(32));
    check_workspace(
        retained
            .saturating_add(regression)
            .saturating_add(forecasts),
    )?;
    let path_work = cells
        .saturating_mul(k)
        .saturating_mul(k.saturating_add(draws.saturating_mul(s.lags)));
    let var_work = n.saturating_mul(design).saturating_mul(design);
    let sort_work = cells
        .saturating_mul(draws)
        .saturating_mul(draws.checked_ilog2().unwrap_or(0) as usize);
    check_work(
        path_work.saturating_add(var_work).saturating_add(sort_work),
        "factor prediction",
    )?;
    let scores = f.scores.concat();
    let dynamics = var(
        &scores,
        &VarSpec {
            names: (0..k).map(|j| format!("factor{j}")).collect(),
            lags: s.lags,
            horizon: h,
            intercept: true,
        },
    )?;
    let mut mean = vec![vec![0.; p]; h];
    let mut lower = mean.clone();
    let mut upper = mean.clone();
    let mut responses = vec![vec![vec![0.; k]; p]; h + 1];
    for (j, b) in f.loadings.iter().enumerate() {
        let idio = neumaier_sum(f.residuals.iter().map(|e| e[j] * e[j]))? / f.scores.len() as f64;
        for (i, row) in responses.iter_mut().enumerate() {
            for (c, dst) in row[j].iter_mut().enumerate() {
                *dst = scaled_dot_pairs((0..k).map(|a| (b[a], dynamics.irf[(i * k + a) * k + c])))?;
            }
            if i == h {
                continue;
            }
            mean[i][j] = project(centers[j], b, &dynamics.forecasts[i * k..(i + 1) * k], 0.)?;
            let variance = neumaier_sum(projected_terms(
                &dynamics.forecast_covariance[i * k * k..(i + 1) * k * k],
                b,
            ))? + idio;
            let radius = z * variance.sqrt();
            lower[i][j] = mean[i][j] - radius;
            upper[i][j] = mean[i][j] + radius;
        }
    }
    if let Some(boot) = s.bootstrap {
        if draws < 2 {
            return Err(invalid("factor bootstrap needs at least two draws"));
        }
        let pool = dynamics
            .innovations
            .chunks_exact(k)
            .zip(&f.residuals[s.lags..])
            .flat_map(|(a, b)| a.iter().chain(b).copied())
            .collect::<Vec<_>>();
        let pool = center_residuals(&pool, k + p)?;
        let mut paths = (0..cells)
            .map(|_| Vec::with_capacity(draws))
            .collect::<Vec<_>>();
        let mut rng = Pcg64Rng::new(u64::from(boot.seed), 0);
        let last = &scores[scores.len() - k * s.lags..];
        for _ in 0..draws {
            let (sample, _, _) = resample_var(&pool, k + p, h, boot.block_length, false, &mut rng)?;
            let shocks = sample
                .chunks_exact(k + p)
                .flat_map(|v| v[..k].iter().copied())
                .collect::<Vec<_>>();
            let forecast = forecast_path(
                last,
                &dynamics.coefficients,
                &dynamics.spec,
                h,
                true,
                &shocks,
            )?;
            for (i, score) in forecast.chunks_exact(k).enumerate() {
                for (j, b) in f.loadings.iter().enumerate() {
                    paths[i * p + j].push(project(
                        centers[j],
                        b,
                        score,
                        sample[i * (k + p) + k + j],
                    )?);
                }
            }
        }
        let tail = (1. - s.level) / 2.;
        for (d, path) in paths.iter_mut().enumerate() {
            path.sort_by(f64::total_cmp);
            lower[d / p][d % p] =
                quantile_sorted(path, tail)?.ok_or_else(|| invalid("empty factor bootstrap"))?;
            upper[d / p][d % p] = quantile_sorted(path, 1. - tail)?
                .ok_or_else(|| invalid("empty factor bootstrap"))?;
        }
    }
    check_finite(lower.iter().chain(&upper).flatten())?;
    Ok(FactorPrediction {
        dynamics,
        mean,
        lower,
        upper,
        responses,
    })
}

fn projected_terms<'a>(cov: &'a [f64], loading: &'a [f64]) -> impl Iterator<Item = f64> + 'a {
    cov.iter()
        .enumerate()
        .map(move |(i, v)| v * loading[i / loading.len()] * loading[i % loading.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstruction_cancels_the_center_and_shock_against_an_oversized_loading() -> Result<()> {
        // Two negative maxima offset twice the maximum, leaving the small
        // second part of the center intact.
        let center = TwoPartCenter {
            origin: -f64::MAX,
            offset: 7.,
        };
        assert_eq!(project(center, &[f64::MAX], &[2.], -f64::MAX)?, 7.);
        assert!(matches!(
            project(center, &[1.], &[], 0.),
            Err(finstack_quant_core::Error::Input(
                InputError::DimensionMismatch
            ))
        ));
        Ok(())
    }
}
