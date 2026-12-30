//! Project the augmented transition law back into the original panel.
//!
//! Latent coordinates precede the observables in each lag block. When the
//! measurement model spans several probabilities, a single system shock can
//! therefore change several projected quantiles.
use super::{
    common::*,
    gibbs,
    model::*,
    regression::{Regression, alternating, partial},
    variational,
};
use crate::{VarSpec, check_names, check_work, check_workspace};
use finstack_quant_core::{Result, math::linalg::rows_of};

fn validate(spec: &FactorVarSpec, x: &Mat) -> Result<VarSpec> {
    let (t, n) = x.shape();
    let r = spec.panel.rank;
    let m = spec.observed_names.len();
    if m == 0
        || spec.observed.len() != t
        || spec.observed.iter().any(|r| r.len() != m)
        || spec.lags == 0
        || spec.horizon == 0
    {
        return Err(invalid(
            "supply aligned observed rows and positive lag and forecast horizons",
        ));
    }
    check_names(&spec.observed_names, true)?;
    crate::check_finite(spec.observed.iter().flatten())?;
    let (q, steps, paths) = match &spec.method {
        FactorVarMethod::TwoStep => (1, 1, 1),
        FactorVarMethod::Gibbs {
            burn,
            draws,
            tightness,
            ..
        } => {
            if *draws < 2 || *tightness <= 0. || !tightness.is_finite() {
                return Err(invalid(
                    "Gibbs requires at least two draws and a positive Minnesota scale",
                ));
            }
            let d = t.saturating_mul(r);
            let steps = burn.saturating_add(*draws);
            check_workspace(d.saturating_pow(2).saturating_mul(8))?;
            check_work(
                steps.saturating_mul(d.saturating_pow(3)),
                "latent Gibbs sampler",
            )?;
            (1, steps, draws.saturating_add(1))
        }
        FactorVarMethod::Quantile {
            quantiles,
            iterations,
            tolerance,
        }
        | FactorVarMethod::Variational {
            quantiles,
            iterations,
            tolerance,
            ..
        } => {
            controls(quantiles, *iterations, *tolerance)?;
            if let FactorVarMethod::Variational { scale, .. } = spec.method
                && (!scale.is_finite() || scale <= 0.)
            {
                return Err(invalid("positive asymmetric Laplace scale required"));
            }
            (quantiles.len(), *iterations, 1)
        }
    };
    let k = m.saturating_add(r.saturating_mul(q));
    let width = k.saturating_mul(spec.lags);
    if t.saturating_sub(spec.lags) <= width.saturating_add(k) {
        return Err(invalid("too few complete dates for the augmented system"));
    }
    let h = spec.horizon.saturating_add(1);
    let outputs = k.saturating_add(n.saturating_mul(q));
    let cells = outputs.saturating_mul(t.saturating_add(h.saturating_mul(k)).saturating_add(width));
    check_workspace(
        cells
            .saturating_mul(paths)
            .saturating_mul(12)
            .saturating_add(
                t.saturating_add(n)
                    .saturating_mul(k.saturating_pow(2))
                    .saturating_mul(6),
            ),
    )?;
    let dynamics = t
        .saturating_mul(width.saturating_pow(2))
        .saturating_mul(k)
        .saturating_add(
            h.saturating_mul(k)
                .saturating_mul(k)
                .saturating_mul(width.saturating_add(outputs)),
        );
    check_work(
        dynamics.saturating_mul(paths).saturating_add(
            x.len()
                .saturating_mul((r + m + 1).saturating_pow(2))
                .saturating_mul(steps)
                .saturating_mul(q),
        ),
        "factor VAR",
    )?;
    let mut names = if q == 1 {
        columns(r)
    } else {
        (1..=q)
            .flat_map(|i| columns(r).into_iter().map(move |s| format!("q{i}_{s}")))
            .collect()
    };
    names.extend(spec.observed_names.clone());
    check_names(&names, true)?;
    Ok(VarSpec {
        names,
        lags: spec.lags,
        intercept: true,
        horizon: spec.horizon,
    })
}

pub(super) struct Map {
    pub probability: Option<f64>,
    pub intercept: Vector,
    pub coefficients: Mat,
    pub errors: Vec<Vec<f64>>,
    pub iterations: usize,
    pub converged: bool,
}

impl Map {
    fn project(&self, x: &Mat) -> Result<Vec<Vec<f64>>> {
        let mut y = x * self.coefficients.transpose();
        for mut row in y.row_iter_mut() {
            row += self.intercept.transpose()
        }
        crate::check_finite(y.iter())?;
        Ok(rows_of(&y))
    }
}

pub(super) fn project(
    states: &Mat,
    maps: Vec<Map>,
    beta: &[f64],
    cov: &[f64],
    forecast: &[f64],
    irf: &[f64],
) -> Result<FactorVarPath> {
    let k = states.ncols();
    let forecasts = Mat::from_row_slice(forecast.len() / k, k, forecast);
    let irfs: Vec<_> = irf
        .chunks_exact(k * k)
        .map(|v| Mat::from_row_slice(k, k, v))
        .collect();
    let mut measurements = Vec::new();
    for map in maps {
        let mut responses = Vec::with_capacity(irfs.len());
        for impact in &irfs {
            let y = &map.coefficients * impact;
            crate::check_finite(y.iter())?;
            responses.push(rows_of(&y));
        }
        measurements.push(FactorMeasurement {
            probability: map.probability,
            intercept: map.intercept.as_slice().to_vec(),
            loadings: rows_of(&map.coefficients),
            fitted: map.project(states)?,
            forecasts: map.project(&forecasts)?,
            responses,
            signal_errors: map.errors,
            iterations: map.iterations,
            converged: map.converged,
        });
    }
    Ok(FactorVarPath {
        states: rows_of(states),
        coefficients: beta
            .chunks_exact(beta.len() / k)
            .map(<[f64]>::to_vec)
            .collect(),
        covariance: cov.chunks_exact(k).map(<[f64]>::to_vec).collect(),
        forecasts: rows_of(&forecasts),
        responses: irfs.iter().map(rows_of).collect(),
        measurements,
    })
}

fn estimate(
    spec: &FactorVarSpec,
    x: &Mat,
    observed: &Mat,
    model: &VarSpec,
) -> Result<FactorVarPath> {
    let z = with_constant(observed);
    let (residual, _) = partial(x, &z)?;
    let r = spec.panel.rank;
    let start = principal(&residual, r)?;
    let k = model.names.len();
    let mut states = Mat::zeros(x.nrows(), k);
    states
        .columns_mut(k - observed.ncols(), observed.ncols())
        .copy_from(observed);
    let mut maps = vec![];
    match &spec.method {
        FactorVarMethod::TwoStep => {
            states.columns_mut(0, r).copy_from(&start);
            let (_, b) = partial(x, &with_constant(&states))?;
            maps.push(Map {
                probability: None,
                intercept: b.column(0).into_owned(),
                coefficients: b.columns(1, k).into_owned(),
                errors: vec![],
                iterations: 1,
                converged: true,
            });
        }
        FactorVarMethod::Quantile {
            quantiles,
            iterations,
            tolerance,
        }
        | FactorVarMethod::Variational {
            quantiles,
            iterations,
            tolerance,
            ..
        } => {
            for (i, &probability) in quantiles.iter().enumerate() {
                let (f, l, effects, errors, sweeps, converged) =
                    if let FactorVarMethod::Variational { scale, .. } = spec.method {
                        let vb = variational::fit(
                            x,
                            &start,
                            &z,
                            probability,
                            *iterations,
                            *tolerance,
                            scale,
                        )?;
                        (
                            vb.factors,
                            vb.loadings,
                            vb.observed,
                            rows_of(&vb.errors),
                            vb.iterations,
                            vb.converged,
                        )
                    } else {
                        let method = Regression {
                            probability,
                            solver: FactorQuantileSolver::Exact,
                            bandwidth: 1.,
                            iterations: *iterations,
                            tolerance: *tolerance,
                        };
                        let fit = alternating(x, &start, &z, &Mat::zeros(x.len(), 0), method)?;
                        (
                            fit.f,
                            fit.l,
                            fit.effects,
                            vec![],
                            fit.trace.len(),
                            fit.converged,
                        )
                    };
                states.columns_mut(i * r, r).copy_from(&f);
                let mut loadings = Mat::zeros(x.ncols(), k);
                loadings.columns_mut(i * r, r).copy_from(&l);
                let m = observed.ncols();
                loadings
                    .columns_mut(k - m, m)
                    .copy_from(&effects.columns(1, m));
                maps.push(Map {
                    probability: Some(probability),
                    intercept: effects.column(0).into_owned(),
                    coefficients: loadings,
                    errors,
                    iterations: sweeps,
                    converged,
                });
            }
        }
        FactorVarMethod::Gibbs { .. } => return Err(failed()),
    }
    let law = crate::var(&row_major(&states), model)?;
    project(
        &states,
        maps,
        &law.coefficients,
        &law.covariance,
        &law.forecasts,
        &law.irf,
    )
}

/// Estimate a factor-augmented VAR with observed series ordered last.
///
/// PCA conditions on current observables. Gibbs sampling jointly updates
/// measurements, latent trajectories and the conjugate transition parameters.
/// Quantile methods stack all probability-specific factors in a single
/// transition. Their forecasts are fixed-parameter scenarios and may cross.
/// Shocks are recursive unit standard deviations in the stated system order.
///
/// # Arguments
///
/// * `spec` - [`crate::FactorVarSpec`] aligns two complete matrices by date, oldest
///   first. Put measurements in `panel.values` and observed transition variables in
///   `observed`, each in its own label order. Choose a positive rank below both panel
///   dimensions, a positive lag count and a positive horizon in sampling periods.
///   Quantile methods expand the transition by one latent block per requested
///   probability.
///
/// # Returns
///
/// The joint transition path and its panel projections. System forecasts
/// start at step one and responses include impact. Gibbs fits also return
/// individual paths and average their derived quantities. For quantile fits,
/// inspect measurement convergence and `crossings` before interpreting tails.
///
/// # Errors
///
/// Rejects malformed data, insufficient rank or observations, numerical
/// failures, unsupported settings and estimates exceeding work limits.
///
/// # References
///
/// Bernanke, Boivin and Eliasz (2004), [Measuring the Effects of Monetary Policy:
/// A Factor-Augmented Vector Autoregressive (FAVAR) Approach](https://www.nber.org/papers/w10220),
/// motivate the Gaussian factor-augmented system. The quantile methods
/// instead stack probability-specific factors in one transition.
pub fn factor_var(spec: &FactorVarSpec) -> Result<FactorVarFit> {
    let x = panel(&spec.panel)?;
    let model = validate(spec, &x)?;
    let observed = matrix(&spec.observed);
    let (path, draws) = if matches!(spec.method, FactorVarMethod::Gibbs { .. }) {
        gibbs::estimate(spec, &x, &observed, &model)?
    } else {
        (estimate(spec, &x, &observed, &model)?, Vec::new())
    };
    let crossings = path
        .measurements
        .windows(2)
        .map(|w| crossings(&w[0].forecasts, &w[1].forecasts))
        .sum();
    Ok(FactorVarFit {
        n_obs: x.nrows() - spec.lags,
        panel_names: spec.panel.names.clone(),
        system_names: model.names,
        path,
        crossings,
        draws,
    })
}
