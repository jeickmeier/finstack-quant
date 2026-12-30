//! Quantile-specific interactive regressions, model comparison and growth risk.
//!
//! Each probability has its own score and loading spaces. Compare projectors
//! across probabilities to avoid interpreting sign changes as economic shifts.
use super::{
    common::*,
    inference,
    model::*,
    regression::{Measurement, Regression, alternating},
};
use crate::{QuantileSpec, quantile, regression::quantile::check_loss};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{cbrt, log},
        linalg::rows_of,
    },
};

fn validate(spec: &QuantileFactorsSpec, x: &Mat) -> Result<Mat> {
    controls(&spec.quantiles, spec.iterations, spec.tolerance)?;
    let (t, n) = x.shape();
    let r = spec.panel.rank;
    if !spec.bandwidth.is_finite() || spec.bandwidth <= 0. || spec.hac_lags >= t {
        return Err(invalid(
            "expected positive kernel bandwidth and HAC lag below sample length",
        ));
    }
    let mut copies = spec.quantiles.len().saturating_mul(r);
    if let Some(b) = &spec.block_test {
        if b.replications < 2
            || b.block_length == 0
            || b.block_length >= t
            || spec.quantiles.len() < 2
        {
            return Err(invalid(
                "need at least two probabilities and replications, with a positive block length below the sample length",
            ));
        }
        copies = copies.saturating_add(b.replications.saturating_mul(2));
        crate::check_workspace(
            n.saturating_mul(n)
                .saturating_mul(12)
                .saturating_add(b.replications),
        )?;
    }
    if let Some(g) = &spec.growth {
        if g.target.len() != t
            || t.saturating_sub(g.horizon) <= r + 1
            || g.horizon == 0
            || !(g.alpha >= spec.quantiles[0]
                && g.alpha <= spec.quantiles[spec.quantiles.len() - 1])
        {
            return Err(invalid(
                "growth needs aligned observations, positive supported lead and alpha inside the probability grid",
            ));
        }
        crate::check_finite(&g.target)?;
    }
    let mut k = 0;
    if let Some(c) = &spec.covariates {
        k = c.first().and_then(|a| a.first()).map_or(0, Vec::len);
        if k == 0
            || k >= x.len()
            || c.len() != t
            || c.iter()
                .any(|row| row.len() != n || row.iter().any(|v| v.len() != k))
        {
            return Err(invalid(
                "expected aligned panel covariates with fixed positive width below observation count",
            ));
        }
        crate::check_finite(c.iter().flatten().flatten())?;
    }
    let width = r.saturating_add(k);
    crate::check_workspace(
        x.len().saturating_mul(
            20usize
                .saturating_mul(spec.quantiles.len())
                .saturating_add(k.saturating_mul(4)),
        ),
    )?;
    crate::check_work(
        x.len().saturating_mul(copies).saturating_mul(
            width
                .saturating_pow(2)
                .saturating_mul(
                    spec.iterations
                        .saturating_mul(8)
                        .saturating_add(spec.hac_lags),
                )
                .saturating_add(t.min(n)),
        ),
        "quantile factors",
    )?;
    Ok(match &spec.covariates {
        None => Mat::zeros(x.len(), 0),
        Some(c) => Mat::from_fn(x.len(), k, |i, j| c[i % t][i / t][j]),
    })
}

fn rank_controls(
    x: &Mat,
    principal: &Mat,
    shared: &Mat,
    method: Regression,
    fit: &Measurement,
    loss: f64,
) -> Result<QuantileFactorRank> {
    let (t, n) = x.shape();
    let r = fit.l.ncols();
    let mut losses = Vec::with_capacity(r + 1);
    let mut baseline = Vector::from_column_slice(x.as_slice());
    if shared.ncols() > 0 {
        baseline -= shared * method.fit(shared, &baseline)?
    }
    losses.push(check_loss(baseline.as_slice(), method.probability)? / x.len() as f64);
    for rank in 1..r {
        let reduced = alternating(
            x,
            &principal.columns(0, rank).into_owned(),
            &Mat::zeros(t, 0),
            shared,
            method,
        )?;
        losses.push(
            check_loss((x - reduced.fitted).as_slice(), method.probability)? / x.len() as f64,
        );
    }
    losses.push(loss);
    let inv = 1. / n as f64 + 1. / t as f64;
    let size = n.min(t) as f64;
    let selected = [-inv * log(inv), inv * log(size), log(size) / size]
        .iter()
        .map(|&penalty| {
            let objective = |k: usize| log(losses[k].max(f64::MIN_POSITIVE)) + penalty * k as f64;
            (1..=r).fold(0, |best, k| {
                if objective(k) < objective(best) {
                    k
                } else {
                    best
                }
            })
        })
        .collect();
    let strengths = fit
        .l
        .column_iter()
        .map(|v| finite(v.norm_squared() / n as f64))
        .collect::<Result<Vec<_>>>()?;
    let threshold = strengths[0] / cbrt(size);
    let count = strengths.iter().filter(|&&v| v > threshold).count();
    Ok(QuantileFactorRank {
        losses,
        selected,
        strengths,
        threshold,
        count,
    })
}

fn tails(g: &FactorGrowthSpec, levels: &[f64], forecast: &[f64]) -> Result<(f64, f64)> {
    let mut area = levels[0] * forecast[0];
    let mut value = forecast[0];
    for i in 1..levels.len() {
        let span = levels[i].min(g.alpha) - levels[i - 1];
        if span <= 0. {
            break;
        }
        value =
            forecast[i - 1] + span / (levels[i] - levels[i - 1]) * (forecast[i] - forecast[i - 1]);
        area += span * forecast[i - 1].midpoint(value);
    }
    Ok((finite(value)?, finite(area / g.alpha)?))
}

fn growth(
    g: &FactorGrowthSpec,
    fits: &[QuantileFactorSlice],
    levels: &[f64],
) -> Result<FactorGrowthFit> {
    let t = g.target.len();
    let n = t - g.horizon;
    let mut fitted = vec![Vec::with_capacity(fits.len()); n];
    let mut raw = Vec::new();
    for fit in fits {
        let f = &fit.factors;
        let q = QuantileSpec {
            names: columns(f[0].len()),
            intercept: true,
            quantiles: vec![fit.probability],
            bootstrap: None,
        };
        let x = f[..n].iter().flatten().copied().collect::<Vec<_>>();
        let model = quantile(&x, &g.target[g.horizon..], &q)?;
        for (row, &value) in fitted.iter_mut().zip(&model.fitted[0]) {
            row.push(value)
        }
        let prediction = crate::predict_quantile(&model, &f[t - 1], &q.names)?;
        raw.push(prediction.predictions[0][0]);
    }
    let crossings = raw.windows(2).filter(|w| w[0] > w[1]).count();
    let mut forecast = raw.clone();
    if g.rearrange {
        forecast.sort_by(f64::total_cmp)
    }
    let (growth_at_risk, expected_shortfall) = if g.rearrange || crossings == 0 {
        let (q, e) = tails(g, levels, &forecast)?;
        (Some(q), Some(e))
    } else {
        (None, None)
    };
    Ok(FactorGrowthFit {
        fitted,
        raw,
        forecast,
        crossings,
        growth_at_risk,
        expected_shortfall,
    })
}

/// Estimate probability-specific interactive effects by alternating regressions.
///
/// The initial factors are centered principal components. The final product
/// is normalized without changing fitted values. Rank and bootstrap tests
/// compare subspaces, since individual axes can rotate. Loading errors use
/// a Bartlett sandwich and factor errors assume cross-sectional independence.
/// Direct growth regressions condition on the estimated scores.
///
/// # Arguments
///
/// * `spec` - [`crate::QuantileFactorsSpec`] supplies a complete unscaled
///   date-by-series panel and increasing probabilities in `(0, 1)`. Optional shared
///   regressors add a third axis per cell. Choose a positive bandwidth in residual
///   units for inference and any smoothed objective, a sweep limit and a stopping
///   tolerance. A block test compares the endpoint probabilities. Growth settings pair
///   a separate aligned target with earlier factors.
///
/// # Returns
///
/// One fit and unsmoothed mean check loss per probability. Inspect `converged`
/// on each fit and the count of adjacent crossings. A growth forecast can
/// retain its raw quantiles while withholding both tail summaries if they
/// cross and rearrangement is disabled.
///
/// # Errors
///
/// Rejects unsupported dimensions, rank loss, nonfinite inputs, invalid
/// options, failed conditional fits and excessive work. A block test requires
/// all endpoint estimates and bootstrap fits to converge.
///
/// # References
///
/// Chen, Dolado and Gonzalo (2021), [Quantile Factor Models](https://doi.org/10.3982/ECTA15746),
/// motivate alternating regressions on scores and loadings. Smoothing,
/// common panel regressors and direct growth forecasts are optional here.
///
/// # Examples
///
/// Estimate one median factor with a Gaussian convolution of check loss.
///
/// ```
/// use finstack_quant_econ::{FactorPanelData, FactorQuantileSolver, FactorSmoothingKernel,
///     QuantileFactorsSpec, quantile_factors};
///
/// let result = quantile_factors(&QuantileFactorsSpec {
///     panel: FactorPanelData {
///         names: vec!["x".into(), "y".into(), "z".into()],
///         values: vec![
///             vec![-3., -6., -9.], vec![-2., -4., -6.], vec![-1., -2., -3.],
///             vec![1., 2., 3.], vec![2., 4., 6.], vec![3., 6., 9.],
///         ],
///         rank: 1,
///     },
///     quantiles: vec![0.5],
///     solver: FactorQuantileSolver::Smooth { kernel: FactorSmoothingKernel::Gaussian },
///     iterations: 10, tolerance: 1e-6, bandwidth: 0.5, hac_lags: 0,
///     covariates: None, block_test: None, growth: None,
/// })?;
/// assert_eq!(result.fits.len(), 1);
/// assert_eq!(result.fits[0].factors.len(), 6);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn quantile_factors(spec: &QuantileFactorsSpec) -> Result<QuantileFactorsFit> {
    let x = panel(&spec.panel)?;
    let shared = validate(spec, &x)?;
    let n_obs = x.nrows();
    let principal = principal(&x, spec.panel.rank)?;
    let z = Mat::zeros(n_obs, 0);
    let mut fits = Vec::new();
    let mut losses = Vec::new();
    for &probability in &spec.quantiles {
        let method = Regression {
            probability,
            solver: spec.solver,
            bandwidth: spec.bandwidth,
            iterations: spec.iterations,
            tolerance: spec.tolerance,
        };
        let fit = alternating(&x, &principal, &z, &shared, method)?;
        let residuals = &x - &fit.fitted;
        let loss = finite(check_loss(residuals.as_slice(), probability)? / x.len() as f64)?;
        losses.push(loss);
        let rank = rank_controls(&x, &principal, &shared, method, &fit, loss)?;
        let loading_errors = inference::errors(&fit.f, &residuals, method, spec.hac_lags)?;
        let factor_errors = inference::errors(&fit.l, &residuals.transpose(), method, 0)?;
        let (spanning_r2, canonical_correlations) = inference::spanning(&fit.f, &principal)?;
        fits.push(QuantileFactorSlice {
            probability,
            factors: rows_of(&fit.f),
            loadings: rows_of(&fit.l),
            slopes: fit.slopes.as_slice().to_vec(),
            fitted: rows_of(&fit.fitted),
            loading_errors,
            factor_errors,
            spanning_r2,
            canonical_correlations,
            rank,
            trace: fit.trace,
            converged: fit.converged,
        });
    }
    let crossings = fits
        .windows(2)
        .map(|w| crossings(&w[0].fitted, &w[1].fitted))
        .sum();
    let subspace = if let Some(settings) = &spec.block_test {
        if !fits[0].converged || !fits[fits.len() - 1].converged {
            return Err(invalid("loading comparison requires converged estimates"));
        }
        Some(inference::block(spec, &x, &shared, &fits, settings)?)
    } else {
        None
    };
    let growth = spec
        .growth
        .as_ref()
        .map(|g| growth(g, &fits, &spec.quantiles))
        .transpose()?;
    Ok(QuantileFactorsFit {
        n_obs,
        names: spec.panel.names.clone(),
        losses,
        crossings,
        fits,
        subspace,
        growth,
    })
}
