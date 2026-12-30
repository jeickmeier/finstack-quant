//! Conjugate Bayesian VAR with Minnesota-style shrinkage.
//!
//! Uses the matrix-normal inverse-Wishart update and empirical Bayes grid
//! described in the [Bank of England framework](https://bank-of-england.github.io/bvar/methods/bvar_framework/).
//! The proper prior permits more regressors than observed dates. Conditioning
//! on the training scales and selected grid point excludes their uncertainty.

use crate::{
    VarSpec, check_names, check_workspace,
    series::var::{self, ROOT_LIMIT},
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        distributions::chi_squared_quantile,
        random::{Pcg64Rng, path_stream},
        special_functions::ln_gamma,
        stats::{LeastSquares, mean, quantile_sorted},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Consecutive training observations and a proper conjugate prior for a Bayesian VAR.
///
/// Use [`crate::bvar()`] for a conjugate shrinkage forecast with optional
/// holdout scoring. Use [`crate::bayesian_var()`] to impose structural
/// identification on each draw or specify a different parameter prior.
/// Keep every series on the same time grid and use only information
/// available at training close when setting prior means and scales.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BvarSpec {
    /// Names in column order, positive lag count, optional intercept and positive horizon H.
    pub model: VarSpec,
    /// Finite training rows, oldest first, flattened by date then series. Resolve missing periods before fitting.
    pub x: Vec<f64>,
    /// First own-lag prior coefficient per series, commonly one for levels or zero for growth. Other means are zero.
    pub own_lag: Vec<f64>,
    /// Nonempty grid of positive prior SD multipliers. Smaller values tighten shrinkage.
    /// The first maximizer of training log evidence wins.
    pub tightness: Vec<f64>,
    /// Nonnegative exponent on lag number in prior SD decay. Zero gives every lag equal weight.
    pub decay: f64,
    /// One positive innovation standard deviation per series in input units. Omit to estimate
    /// each training AR(1) residual RMS with intercept. A degenerate estimate is an error.
    #[serde(default)]
    pub scales: Option<Vec<f64>>,
    /// Seed for independent parameter and future innovation streams.
    pub seed: u32,
    /// Number of posterior predictive paths, at least two.
    pub draws: usize,
    /// Include parameters, shocks and forecasts for each draw. Defaults to false.
    #[serde(default)]
    pub retain_draws: bool,
    /// Optional H subsequent rows in training column order, for scoring only.
    #[serde(default)]
    pub actuals: Option<Vec<f64>>,
}

/// One independent posterior parameter draw and a trajectory conditional on it.
///
/// All paths have H rows and k columns, with H and k taken from
/// the model in [`crate::BvarFit`]. Pair forecasts and innovations from the same
/// draw to retain their dependence on the simulated coefficients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BvarDraw {
    /// Coefficients by equation, then optional intercept and lag blocks in series order.
    pub coefficients: Vec<f64>,
    /// Innovation covariance in squared and cross-series units, row-major.
    pub covariance: Vec<f64>,
    /// Maximum absolute companion eigenvalue. Draws at or above the stability boundary remain included.
    pub spectral_radius: f64,
    /// Future shocks in series units, by date then series.
    pub innovations: Vec<f64>,
    /// Simulated path including parameter uncertainty and future shocks, by date then series.
    pub forecasts: Vec<f64>,
}

/// Posterior moments, training evidence and pointwise predictive summaries in original units.
///
/// The coefficient and covariance estimates are analytic posterior means.
/// The predictive paths average simulated systems, including unstable draws.
/// Read `forecast_unavailable` before relying on a mean at distant horizons.
/// Quantiles remain pointwise across paths even when a mean is undefined.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BvarFit {
    /// Series order, lag count, intercept and forecast horizon.
    pub model: VarSpec,
    /// Training dates after conditioning on the initial lag observations.
    pub nobs: usize,
    /// Prior standard deviations used, in series order.
    pub scales: Vec<f64>,
    /// Maximizing prior tightness, conditional on the chosen training scales.
    pub tightness: f64,
    /// Conditional training log marginal likelihoods in input grid order.
    pub log_evidence: Vec<f64>,
    /// Posterior mean coefficients in the equation-major order used by VAR.
    pub coefficients: Vec<f64>,
    /// Row-major term covariance factor V. Conditional coefficient covariance is Sigma ⊗ V in equation-major order.
    pub term_covariance: Vec<f64>,
    /// Posterior degrees of freedom for the inverse-Wishart distribution.
    pub df: usize,
    /// Posterior mean innovation covariance in row-major series order.
    pub covariance: Vec<f64>,
    /// Maximum absolute companion eigenvalue of the posterior mean coefficients.
    pub spectral_radius: f64,
    /// Number of draws at or above the VAR stability boundary, including numerically unresolved unit roots.
    pub unstable_draws: usize,
    /// Simulated predictive means by horizon then series. Null cells have no supported mean.
    pub forecasts: Vec<Option<f64>>,
    /// One reason per horizon, in chronological order. Null when every series has a supported mean.
    pub forecast_unavailable: Vec<Option<String>>,
    /// Pointwise simulated predictive tenth percentiles, flattened by horizon then series.
    pub p10: Vec<f64>,
    /// Pointwise simulated predictive medians, flattened by horizon then series.
    pub p50: Vec<f64>,
    /// Pointwise simulated predictive ninetieth percentiles, flattened by horizon then series.
    pub p90: Vec<f64>,
    /// Joint log predictive density of the entire holdout conditional on training. Higher is better. Absent without actuals.
    pub log_score: Option<f64>,
    /// Fraction of future cells inside their inclusive simulated P10 to P90 interval. Absent without actuals.
    pub coverage: Option<f64>,
    /// Independent posterior draws in generation order, empty unless requested.
    pub draws: Vec<BvarDraw>,
}

/// Estimate a Bayesian VAR and simulate forecasts from its conjugate posterior.
///
/// For k series, use IW(diag(scales²), k + 2). Given innovation covariance
/// Sigma, the coefficient vector for lag l of series j has covariance
/// Sigma × (tightness / (`scales[j]` × l^decay))². Intercepts use 10,000 × Sigma.
/// Draws include unstable systems. Long-horizon simulation averages can be
/// sensitive to rare explosive paths. Keep the stability diagnostics with them.
/// A mean is reported only for horizons strictly below the posterior
/// degrees of freedom minus the number of series plus one. Quantiles,
/// realized coverage, log scores and individual paths remain available.
///
/// # Arguments
///
/// * `spec` - [`crate::BvarSpec`] sets the training window, prior and forecast
///   experiment. For k series and p positive lags, flatten more than p finite
///   rows of `x` by date, oldest first, in `model.names` order. Set a positive
///   horizon H, one own-lag mean per series and a nonempty grid of positive
///   tightnesses. Omit `scales` to estimate them on training data. The first
///   evidence maximum governs all draws. Request at least two seeded paths.
///   For scoring, supply exactly H future rows as `actuals` in the same units
///   and column order. Omit them for an unscored forecast.
///
/// # Returns
///
/// [`crate::BvarFit`] with one evidence value per candidate in grid order,
/// posterior moments at the selected tightness and H × k predictive summaries
/// in step-major order. Supplying H × k actuals also yields joint log density
/// and empirical cell coverage. The fitted posterior uses training rows only.
///
/// # References
///
/// Litterman (1986), [Forecasting With Bayesian Vector Autoregressions—Five Years of Experience](https://doi.org/10.1080/07350015.1986.10509491),
/// motivates the own-lag shrinkage. The conjugate covariance structure
/// follows the [Bank of England BVAR framework](https://bank-of-england.github.io/bvar/methods/bvar_framework/).
///
/// # Examples
///
/// Select shrinkage on the training sample, then score two held-out dates.
///
/// ```
/// use finstack_quant_econ::{BvarSpec, VarSpec, bvar};
///
/// let fit = bvar(&BvarSpec {
///     model: VarSpec { names: vec!["growth".into()], lags: 1, intercept: false, horizon: 2 },
///     x: vec![1., 1., 0., 0., 1.],
///     own_lag: vec![0.], tightness: vec![0.2, 0.5], decay: 1.,
///     scales: Some(vec![1.]), seed: 314, draws: 32, retain_draws: false,
///     actuals: Some(vec![0.4, 0.2]),
/// })?;
/// assert_eq!(fit.log_evidence.len(), 2);
/// assert!(fit.log_score.is_some());
/// assert!(fit.draws.is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dimensions, nonfinite inputs, unsupported scales, excessive
/// work and numerical failures in factorization, simulation or scoring.
pub fn bvar(spec: &BvarSpec) -> Result<BvarFit> {
    bvar_with_draws(spec, None)
}

pub(crate) fn bvar_with_draws(spec: &BvarSpec, retained: Option<Vec<BvarDraw>>) -> Result<BvarFit> {
    validate(spec)?;
    if retained
        .as_ref()
        .is_some_and(|d| !spec.retain_draws || d.len() != spec.draws)
    {
        return Err(Error::Validation(
            "BVAR posterior draw count mismatch".into(),
        ));
    }
    let model = &spec.model;
    let k = model.names.len();
    let scales = match &spec.scales {
        Some(scales) => scales.clone(),
        None => training_scales(&spec.x, k)?,
    };
    let mut best: Option<Posterior> = None;
    let mut log_evidence = Vec::with_capacity(spec.tightness.len());
    for &tightness in &spec.tightness {
        let fit = posterior(&spec.x, spec, &scales, tightness)?;
        log_evidence.push(fit.evidence);
        if best
            .as_ref()
            .is_none_or(|prev| fit.evidence > prev.evidence)
        {
            best = Some(fit);
        }
    }
    let best = best.ok_or_else(numerical)?;
    let mut result = simulate(&best, spec, scales, log_evidence, retained)?;
    if let Some(actuals) = &spec.actuals {
        // p(future | training) = p(training, future) / p(training).
        // Hold the prior and the grid choice fixed in both evidence terms.
        let mut all = spec.x.clone();
        all.extend(actuals);
        let joint = posterior(&all, spec, &result.scales, best.tightness)?;
        result.log_score = Some(crate::ensure_finite_computation(
            joint.evidence - best.evidence,
            NUMERICAL_ERROR,
        )?);
        let hits = actuals
            .iter()
            .enumerate()
            .filter(|&(j, &y)| result.p10[j] <= y && y <= result.p90[j])
            .count();
        result.coverage = Some(hits as f64 / actuals.len() as f64);
    }
    Ok(result)
}

const NUMERICAL_ERROR: &str = "BVAR factorization or predictive result cannot be represented";

pub(crate) fn numerical() -> Error {
    Error::Computation(NUMERICAL_ERROR.into())
}

fn validate(spec: &BvarSpec) -> Result<()> {
    let v = &spec.model;
    let k = v.names.len();
    let path = v.horizon.saturating_mul(k);
    if k == 0
        || v.lags == 0
        || v.horizon == 0
        || spec.draws < 2
        || !spec.x.len().is_multiple_of(k)
        || spec.x.len() / k <= v.lags
        || spec.x.iter().any(|x| !x.is_finite())
        || spec.own_lag.len() != k
        || spec.own_lag.iter().any(|x| !x.is_finite())
        || spec.tightness.is_empty()
        || spec.tightness.iter().any(|&x| x <= 0. || !x.is_finite())
        || !spec.decay.is_finite()
        || spec.decay < 0.
        || spec
            .scales
            .as_ref()
            .is_some_and(|s| s.len() != k || s.iter().any(|&x| x <= 0. || !x.is_finite()))
        || spec
            .actuals
            .as_ref()
            .is_some_and(|a| a.len() != path || a.iter().any(|x| !x.is_finite()))
    {
        return Err(Error::Validation(
            "BVAR needs complete finite rows, one prior mean and positive scale per series, \
             positive tightness, nonnegative decay, positive lags and horizon and at least two draws"
                .into(),
        ));
    }
    check_names(&v.names, false)?;
    let d = v.lags.saturating_mul(k).saturating_add(1).saturating_add(k);
    let n = (spec.x.len() / k)
        .saturating_add(d)
        .saturating_add(spec.actuals.as_ref().map_or(0, |a| a.len() / k));
    let fit_size = d.saturating_mul(n);
    let per_draw = if spec.retain_draws {
        d.saturating_mul(k).saturating_add(path).saturating_add(16)
    } else {
        0
    };
    check_workspace(
        fit_size
            .saturating_mul(14)
            .saturating_add(spec.tightness.len())
            .saturating_add(path.saturating_mul(16))
            .saturating_add(v.horizon.saturating_mul(24))
            .saturating_add(
                path.saturating_add(per_draw)
                    .saturating_add(1)
                    .saturating_mul(spec.draws),
            ),
    )?;
    let work = fit_size
        .saturating_mul(d)
        .saturating_mul(spec.tightness.len().saturating_add(1))
        .saturating_add(
            spec.draws
                .saturating_mul(d.saturating_pow(3).saturating_add(path.saturating_mul(d))),
        );
    crate::checks::check_work(work, "BVAR design, grid or simulation workload")?;
    Ok(())
}

fn training_scales(x: &[f64], k: usize) -> Result<Vec<f64>> {
    (0..k)
        .map(|i| {
            let s: Vec<_> = x.chunks_exact(k).map(|row| row[i]).collect();
            let n = s.len() - 1;
            let ar = LeastSquares::fit(&s[..n], 1, &s[1..], true, None)?;
            let sd =
                ar.residuals().iter().copied().fold(0.0, elementary::hypot) / (n as f64).sqrt();
            let spread = s.iter().map(|y| (y - s[0]).abs()).fold(0., f64::max);
            if !sd.is_finite() || sd <= 32. * f64::EPSILON * spread {
                return Err(Error::Validation(
                    "BVAR needs positive training AR residual scales or supplied scales".into(),
                ));
            }
            Ok(sd)
        })
        .collect()
}

pub(crate) fn log_abs_diag(matrix: &DMatrix<f64>) -> Result<f64> {
    let mut sum = NeumaierAccumulator::new();
    for &entry in matrix.diagonal().iter() {
        let abs = entry.abs();
        if !abs.is_finite() || abs == 0.0 {
            return Err(numerical());
        }
        sum.add(elementary::log(abs))?;
    }
    sum.get_total()
}

struct Posterior {
    tightness: f64,
    evidence: f64,
    law: Conjugate,
}

pub(crate) struct Conjugate {
    pub(crate) df: usize,
    pub(crate) beta: DMatrix<f64>,
    // Upper triangles with R_x'R_x = coefficient precision, R_y'R_y = IW scale.
    pub(crate) rx: DMatrix<f64>,
    pub(crate) ry: DMatrix<f64>,
}

fn posterior(x: &[f64], spec: &BvarSpec, scales: &[f64], tightness: f64) -> Result<Posterior> {
    let v = &spec.model;
    let k = scales.len();
    let n = x.len() / k - v.lags;
    let m = k * v.lags + usize::from(v.intercept);
    let mut augmented = joint_data(x, v, m + k);
    minnesota_rows(
        &mut augmented,
        v,
        &spec.own_lag,
        scales,
        tightness,
        spec.decay,
    )?;
    let log_prior = neumaier_sum((0..m).map(|j| elementary::log(augmented[(n + j, j)])))?;
    let log_scale = neumaier_sum(scales.iter().map(|s| elementary::log(*s)))?;
    let law = factor(augmented, m, k, k + 2 + n)?;
    let evidence = law.log_evidence(n, log_prior, log_scale)?;
    Ok(Posterior {
        tightness,
        evidence,
        law,
    })
}

pub(crate) fn joint_data(x: &[f64], v: &VarSpec, extra: usize) -> DMatrix<f64> {
    let k = v.names.len();
    let n = x.len() / k - v.lags;
    let offset = usize::from(v.intercept);
    let width = k * v.lags;
    let m = width + offset;
    // Augmented QR avoids normal equations and the cancellation in subtracting
    // fitted cross-products from observed cross-products to obtain the IW scale.
    let mut augmented = DMatrix::zeros(n + extra, m + k);
    let lagged = var::lag_design(x, v, n);
    for i in 0..n {
        if v.intercept {
            augmented[(i, 0)] = 1.;
        }
        for j in 0..width {
            augmented[(i, offset + j)] = lagged[i * width + j];
        }
        for j in 0..k {
            augmented[(i, m + j)] = x[width + i * k + j];
        }
    }
    augmented
}

pub(crate) fn minnesota_rows(
    augmented: &mut DMatrix<f64>,
    v: &VarSpec,
    own_lag: &[f64],
    scales: &[f64],
    tightness: f64,
    decay: f64,
) -> Result<()> {
    let k = scales.len();
    let width = k * v.lags;
    let offset = usize::from(v.intercept);
    let m = width + offset;
    let n = augmented.nrows() - m - k;
    if v.intercept {
        augmented[(n, 0)] = 0.01;
    }
    for j in 0..width {
        let lag = (j / k + 1) as f64;
        let root = scales[j % k] * elementary::pow(lag, decay) / tightness;
        if !root.is_finite() || root <= 0. {
            return Err(numerical());
        }
        augmented[(n + offset + j, offset + j)] = root;
        if j < k {
            augmented[(n + offset + j, m + j)] =
                crate::ensure_finite_computation(root * own_lag[j], NUMERICAL_ERROR)?;
        }
    }
    for j in 0..k {
        augmented[(n + m + j, m + j)] = scales[j];
    }
    Ok(())
}

pub(crate) fn factor(augmented: DMatrix<f64>, m: usize, k: usize, df: usize) -> Result<Conjugate> {
    let upper = augmented.qr().unpack_r();
    let rx = upper.view((0, 0), (m, m)).into_owned();
    let ry = upper.view((m, m), (k, k)).into_owned();
    let beta = rx
        .solve_upper_triangular(&upper.view((0, m), (m, k)))
        .ok_or_else(numerical)?;
    Ok(Conjugate { df, beta, rx, ry })
}

impl Conjugate {
    pub(crate) fn log_evidence(&self, n: usize, log_prior: f64, log_scale: f64) -> Result<f64> {
        let k = self.beta.ncols();
        let df = self.df;
        let df0 = df - n;
        let gamma = |nu: usize| -> Result<f64> {
            let terms = (0..k)
                .map(|j| ln_gamma((nu - j) as f64 * 0.5))
                .collect::<Result<Vec<_>>>()?;
            neumaier_sum(terms)
        };
        let evidence = -0.5 * (n * k) as f64 * elementary::log(std::f64::consts::PI)
            + k as f64 * (log_prior - log_abs_diag(&self.rx)?)
            + df0 as f64 * log_scale
            - df as f64 * log_abs_diag(&self.ry)?
            + gamma(df)?
            - gamma(df0)?;
        crate::ensure_finite_computation(evidence, NUMERICAL_ERROR)
    }
}

pub(crate) fn normals(rng: &mut Pcg64Rng, n: usize, k: usize) -> Result<DMatrix<f64>> {
    let mut z = DMatrix::zeros(n, k);
    for elt in z.iter_mut() {
        *elt = rng.normal(0., 1.)?;
    }
    Ok(z)
}

pub(crate) fn inverse_wishart_factor(
    ry: &DMatrix<f64>,
    df: usize,
    parameters: &mut Pcg64Rng,
) -> Result<DMatrix<f64>> {
    let k = ry.ncols();
    // Bartlett decomposition: if A A' ~ Wishart(I, df) then F = A^-1 R_y
    // gives Sigma = F' F ~ IW(R_y' R_y, df). F need not be triangular.
    let mut a = DMatrix::zeros(k, k);
    for j in 0..k {
        let mut u = parameters.uniform();
        while u == 0. {
            u = parameters.uniform();
        }
        a[(j, j)] = chi_squared_quantile(u, (df - j) as f64)?.sqrt();
        for i in j + 1..k {
            a[(i, j)] = parameters.normal(0., 1.)?;
        }
    }
    a.solve_lower_triangular(ry).ok_or_else(numerical)
}

impl Conjugate {
    pub(crate) fn conditional_beta(
        &self,
        f: &DMatrix<f64>,
        parameters: &mut Pcg64Rng,
    ) -> Result<DMatrix<f64>> {
        let (m, k) = self.beta.shape();
        let z = normals(parameters, m, k)?;
        Ok(&self.beta + self.rx.solve_upper_triangular(&z).ok_or_else(numerical)? * f)
    }
}

fn draw(
    fit: &Conjugate,
    spec: &BvarSpec,
    parameters: &mut Pcg64Rng,
    shocks: &mut Pcg64Rng,
) -> Result<BvarDraw> {
    let (_, k) = fit.beta.shape();
    let f = inverse_wishart_factor(&fit.ry, fit.df, parameters)?;
    let beta = fit.conditional_beta(&f, parameters)?;
    let sigma = f.transpose() * &f;
    let model = &spec.model;
    let innovations = f.transpose() * normals(shocks, k, model.horizon)?;
    if beta
        .iter()
        .chain(&sigma)
        .chain(&innovations)
        .any(|v| !v.is_finite())
        || sigma.diagonal().iter().any(|&v| v <= 0.)
    {
        return Err(numerical());
    }
    let spectral_radius = var::companion_radius(beta.as_slice(), sigma.as_slice(), model)?;
    let last = &spec.x[spec.x.len() - model.lags * k..];
    let forecasts = var::forecast_path(
        last,
        beta.as_slice(),
        model,
        model.horizon,
        true,
        innovations.as_slice(),
    )?;
    Ok(BvarDraw {
        coefficients: beta.data.into(),
        covariance: sigma.data.into(),
        spectral_radius,
        innovations: innovations.data.into(),
        forecasts,
    })
}

impl BvarDraw {
    // Seeded draws involve platform elementary functions and matrix products.
    // Verify each field independently within a binary64 roundoff budget, and
    // never allow that budget to move a draw across the stability boundary.
    fn verifies(&self, generated: &Self) -> bool {
        fn agrees(a: &[f64], b: &[f64]) -> bool {
            a.len() == b.len()
                && a.iter().zip(b).all(|(x, y)| {
                    x.is_finite()
                        && y.is_finite()
                        && (x - y).abs() <= 64. * f64::EPSILON * y.abs().max(1.)
                })
        }
        (self.spectral_radius >= ROOT_LIMIT) == (generated.spectral_radius >= ROOT_LIMIT)
            && self.spectral_radius >= 0.
            && agrees(&[self.spectral_radius], &[generated.spectral_radius])
            && agrees(&self.coefficients, &generated.coefficients)
            && agrees(&self.covariance, &generated.covariance)
            && agrees(&self.innovations, &generated.innovations)
            && agrees(&self.forecasts, &generated.forecasts)
    }
}

fn simulate(
    fit: &Posterior,
    spec: &BvarSpec,
    scales: Vec<f64>,
    log_evidence: Vec<f64>,
    retained: Option<Vec<BvarDraw>>,
) -> Result<BvarFit> {
    let mut retained = retained.map(Vec::into_iter);
    let tightness = fit.tightness;
    let fit = &fit.law;
    let (m, k) = fit.beta.shape();
    let size = spec.model.horizon * k;
    // An h-step path is a polynomial of degree at most h in coefficients
    // and innovations. Each marginal is a scaled t(df-k+1). Hölder's
    // inequality bounds each product even though the scales are shared.
    let limit = fit.df - k + 1;
    let scalar_ar = k == 1
        && spec.model.lags == 1
        && !spec.model.intercept
        && spec.x.last().is_some_and(|&y| y != 0.);
    let forecast_unavailable: Vec<_> = (1..=spec.model.horizon)
        .map(|h| {
            (h >= limit).then(|| {
                if scalar_ar {
                    format!("Horizon {h} has no finite mean. Its own-lag power requires a moment below {limit}.")
                } else {
                    format!("Horizon {h} is outside the verified mean range. Use horizons below {limit} or supply more training rows.")
                }
            })
        })
        .collect();
    let covariance = fit.ry.transpose() * &fit.ry / (fit.df - k - 1) as f64;
    let root = fit
        .rx
        .solve_upper_triangular(&DMatrix::identity(m, m))
        .ok_or_else(numerical)?;
    let term_covariance = &root * root.transpose();
    if covariance
        .iter()
        .chain(&term_covariance)
        .chain(&fit.beta)
        .any(|v| !v.is_finite())
        || covariance
            .diagonal()
            .iter()
            .chain(term_covariance.diagonal().iter())
            .any(|&v| v <= 0.)
    {
        return Err(numerical());
    }
    let radius = var::companion_radius(fit.beta.as_slice(), covariance.as_slice(), &spec.model)?;
    let mut parameters = Pcg64Rng::new(u64::from(spec.seed), 0);
    let mut draws = Vec::with_capacity(if spec.retain_draws { spec.draws } else { 0 });
    let mut unstable_draws = 0;
    let mut paths = DMatrix::zeros(spec.draws, size);
    for i in 0..spec.draws {
        // Give each draw a separate innovation stream so extending the horizon
        // cannot alter earlier forecasts in any trajectory. No draw reaches
        // the parameters' stream 0: path_stream is one-to-one and its input
        // for 0 is above 2^62.
        let mut shocks = Pcg64Rng::new(u64::from(spec.seed), path_stream(i as u64));
        let generated = draw(fit, spec, &mut parameters, &mut shocks)?;
        let d = match &mut retained {
            Some(records) => records
                .next()
                .filter(|d| d.verifies(&generated))
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "BVAR retained draw {i} disagrees with seeded replay"
                    ))
                })?,
            None => generated,
        };
        unstable_draws += usize::from(d.spectral_radius >= ROOT_LIMIT);
        for (j, y) in d.forecasts.iter().enumerate() {
            paths[(i, j)] = *y;
        }
        if spec.retain_draws {
            draws.push(d);
        }
    }
    let mut forecasts = Vec::with_capacity(size);
    let mut p10 = Vec::with_capacity(size);
    let mut p50 = Vec::with_capacity(size);
    let mut p90 = Vec::with_capacity(size);
    for (j, col) in paths
        .as_mut_slice()
        .chunks_exact_mut(spec.draws)
        .enumerate()
    {
        forecasts.push(if forecast_unavailable[j / k].is_none() {
            Some(crate::ensure_finite_computation(
                mean(col)?.ok_or_else(numerical)?,
                NUMERICAL_ERROR,
            )?)
        } else {
            None
        });
        col.sort_unstable_by(f64::total_cmp);
        for (p, out) in [(0.1, &mut p10), (0.5, &mut p50), (0.9, &mut p90)] {
            out.push(quantile_sorted(col, p)?.ok_or_else(numerical)?);
        }
    }
    Ok(BvarFit {
        model: spec.model.clone(),
        nobs: fit.df - k - 2,
        scales,
        tightness,
        log_evidence,
        coefficients: fit.beta.as_slice().to_vec(),
        term_covariance: term_covariance.data.into(),
        df: fit.df,
        covariance: covariance.data.into(),
        spectral_radius: radius,
        unstable_draws,
        forecasts,
        forecast_unavailable,
        p10,
        p50,
        p90,
        draws,
        log_score: None,
        coverage: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::series::bvar_example;

    fn close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (&a, &b) in actual.iter().zip(expected) {
            assert!((a - b).abs() < 2e-10, "{a} differs from {b}");
        }
    }

    #[test]
    fn replay_rejects_draws_from_another_seed_or_count() {
        let mut spec = bvar_example();
        spec.retain_draws = true;
        let original = bvar(&spec).unwrap();
        let replay = bvar_with_draws(&spec, Some(original.draws.clone())).unwrap();
        assert_eq!(replay, original);
        let wrong = BvarSpec {
            seed: 7,
            ..spec.clone()
        };
        assert!(bvar_with_draws(&wrong, Some(original.draws.clone())).is_err());
        spec.draws = 12;
        assert!(bvar_with_draws(&spec, Some(original.draws)).is_err());
    }

    #[test]
    fn independent_sequential_student_reference() {
        // Rscript --vanilla finstack-quant/econ/tests/reference/bayesian.R
        let fit = bvar(&bvar_example()).unwrap();
        assert_eq!((fit.df, fit.nobs), (10, 6));
        close(&fit.log_evidence, &[-50.63398304626109, -47.97320478611844]);
        close(
            &[fit.tightness, fit.log_score.unwrap()],
            &[0.5, -10.92411022911082],
        );
        close(
            &fit.coefficients,
            &[
                2.268695278171363,
                0.4608813856910325,
                0.0473130410093239,
                7.659433630985494,
                1.4371867019536773,
                0.03431191390541417,
            ],
        );
        close(
            &fit.covariance,
            &[
                1.910618434369191,
                1.570821882088849,
                1.570821882088849,
                58.04693260011773,
            ],
        );
        close(
            &fit.term_covariance[..3],
            &[
                0.6158698149965685,
                -0.07929730407205388,
                -0.01655722978386944,
            ],
        );
    }

    #[test]
    fn predictive_draws_match_posterior_moments_and_recursion() {
        let mut spec = bvar_example();
        spec.draws = 2048;
        spec.retain_draws = true;
        let fit = bvar(&spec).unwrap();
        // Sequential Gaussian conditioning in tests/reference/bayesian.R with
        // lambda=0.5. Five inverse-Wishart and matrix-normal Monte Carlo SEs
        // for 2,048 draws. The central Student t (9 df) interval has 80% mass.
        use finstack_quant_core::math::stats::mean;
        assert_eq!(fit.draws.len(), 2048);
        assert!(fit.unstable_draws > 0 && fit.unstable_draws < spec.draws);
        for (j, (target, budget)) in [
            (1.9106184343693766, 0.13350852182231707),
            (1.5708218820906024, 0.4936566951181185),
            (1.5708218820905944, 0.4936566951181185),
            (58.046932600134014, 4.0561527243515085),
        ]
        .into_iter()
        .enumerate()
        {
            let values: Vec<_> = fit.draws.iter().map(|p| p.covariance[j]).collect();
            assert!((mean(&values).unwrap().unwrap() - target).abs() < budget);
        }
        for (j, (target, budget)) in [
            (2.268695278170776, 0.11984956704956413),
            (0.4608813856911177, 0.028033503426726954),
            (0.047313041009331105, 0.007427585934205085),
            (7.6594336309800966, 0.6606008454957341),
            (1.4371867019544597, 0.1545183392965017),
            (0.034311913905480135, 0.04094023590505699),
        ]
        .into_iter()
        .enumerate()
        {
            let values: Vec<_> = fit.draws.iter().map(|p| p.coefficients[j]).collect();
            assert!((mean(&values).unwrap().unwrap() - target).abs() < budget);
        }
        for (j, (center, budget, half)) in [
            (6.2518736341578975, 0.19136464627763122, 2.112592086424204),
            (18.268731167148996, 1.0547860141765526, 11.644431872684862),
        ]
        .into_iter()
        .enumerate()
        {
            assert!((fit.forecasts[j].unwrap() - center).abs() < budget);
            let inside = fit
                .draws
                .iter()
                .filter(|d| (d.forecasts[j] - center).abs() <= half)
                .count();
            assert!((1548..=1728).contains(&inside));
        }
        // Separate routing check. Replay each saved path through the same
        // public model's VAR projection kernel, without a second recurrence.
        for draw in &fit.draws {
            let path = var::forecast_path(
                &[7., 16.],
                &draw.coefficients,
                &spec.model,
                2,
                true,
                &draw.innovations,
            )
            .unwrap();
            assert_eq!(draw.forecasts, path);
        }
    }

    #[test]
    fn simulated_mean_is_as_precise_as_independent_draws() {
        // Predictive mean and 1.96 standard errors of 100,000 independent
        // draws from tests/reference/bayesian.R. More than 5 of 20 correct
        // intervals miss with probability 3.3e-4.
        let (center, band) = (0.3636363636363636, 0.01173669177768154);
        let mut spec = BvarSpec {
            model: VarSpec {
                names: vec!["return".into()],
                lags: 1,
                intercept: false,
                horizon: 1,
            },
            x: vec![1., -1., 2., 1., -2., 1., 3., 2.],
            own_lag: vec![0.],
            scales: Some(vec![1.]),
            tightness: vec![1.],
            decay: 1.,
            seed: 0,
            draws: 100_000,
            retain_draws: false,
            actuals: None,
        };
        let misses = (0..20)
            .filter(|&seed| {
                spec.seed = seed;
                (bvar(&spec).unwrap().forecasts[0].unwrap() - center).abs() > band
            })
            .count();
        assert!(misses <= 5, "{misses} of 20 intervals miss");
    }

    #[test]
    fn weak_prior_recovers_reduced_form_coefficients_and_forecasts() {
        let mut spec = bvar_example();
        spec.tightness = vec![1e6];
        spec.model.intercept = false;
        let ols = crate::var(&spec.x, &spec.model).unwrap();
        let fit = bvar(&spec).unwrap();
        // No-intercept NumPy SVD on the six adjacent pairs.
        let coefficients = [
            1.1951715269423824,
            0.01360600655411303,
            5.0648359397685345,
            -0.450740448832289,
        ];
        close(&ols.coefficients, &coefficients);
        close(&fit.coefficients, &coefficients);
        let path = var::forecast_path(
            &spec.x[spec.x.len() - 2..],
            &fit.coefficients,
            &fit.model,
            2,
            false,
            &[],
        )
        .unwrap();
        let reference = [
            8.583896793462486,
            28.242004397063116,
            10.643489934686109,
            30.746215244936977,
        ];
        close(&ols.forecasts, &reference);
        close(&path, &reference);
    }

    #[test]
    fn scoring_vintage_and_horizon_do_not_change_the_prior_or_draws() {
        let mut spec = bvar_example();
        spec.scales = None;
        let a = bvar(&spec).unwrap();
        spec.actuals = Some(vec![10000.; 4]);
        let b = bvar(&spec).unwrap();
        assert_eq!(a.scales, b.scales);
        assert_eq!(a.log_evidence, b.log_evidence);
        assert_eq!(a.forecasts, b.forecasts);
        assert_ne!(a.log_score, b.log_score);
        spec.actuals = None;
        spec.model.horizon = 4;
        let c = bvar(&spec).unwrap();
        assert_eq!(c.log_score, None);
        assert_eq!(a.forecasts, c.forecasts[..4]);
        assert_eq!(a.p10, c.p10[..4]);
        assert_eq!(a.p90, c.p90[..4]);
    }

    #[test]
    fn scalar_mean_ends_before_the_fourth_moment_but_quantiles_continue() {
        let mut spec = BvarSpec {
            model: VarSpec {
                names: vec!["return".into()],
                lags: 1,
                intercept: false,
                horizon: 6,
            },
            x: vec![1., 1.],
            own_lag: vec![0.],
            scales: Some(vec![1.]),
            tightness: vec![1.],
            decay: 1.,
            seed: 1,
            draws: 2048,
            retain_draws: true,
            actuals: Some(vec![1.; 6]),
        };
        for seed in [1, 2] {
            spec.seed = seed;
            let fit = bvar(&spec).unwrap();
            assert_eq!(fit.df, 4);
            assert!(fit.forecasts[..3].iter().all(Option::is_some));
            assert_eq!(fit.forecasts[3..], [None; 3]);
            assert!(fit.forecast_unavailable[..3].iter().all(Option::is_none));
            assert!(
                fit.forecast_unavailable[3..]
                    .iter()
                    .all(|s| s.as_ref().is_some_and(|msg| msg.contains("no finite mean")))
            );
            assert_eq!(fit.draws.len(), spec.draws);
            assert!(
                fit.draws
                    .iter()
                    .all(|d| d.forecasts.iter().all(|x| x.is_finite()))
            );
            assert!(fit.unstable_draws > 0);
            assert!(fit.log_score.is_some() && fit.coverage.is_some());
            assert!(
                fit.p10
                    .iter()
                    .chain(&fit.p50)
                    .chain(&fit.p90)
                    .all(|x| x.is_finite())
            );
        }
    }

    #[test]
    fn multivariate_support_limits_means_by_date_without_refitting() {
        let mut spec = bvar_example();
        spec.retain_draws = true;
        spec.actuals = None;
        spec.model.horizon = 8;
        let short = bvar(&spec).unwrap();
        spec.model.horizon = 10;
        let long = bvar(&spec).unwrap();
        assert_eq!(long.df, 10);
        assert_eq!(short.forecasts, long.forecasts[..16]);
        assert!(long.forecasts[..16].iter().all(Option::is_some));
        assert_eq!(long.forecasts[16..], [None; 4]);
        assert!(
            long.forecast_unavailable[8]
                .as_ref()
                .unwrap()
                .contains("outside the verified")
        );
        for (a, b) in short.draws.iter().zip(&long.draws) {
            assert_eq!(a.forecasts, b.forecasts[..16]);
        }
        spec.x.extend([8., 11., 9., 13.]);
        let longer_history = bvar(&spec).unwrap();
        assert!(longer_history.forecasts.iter().all(Option::is_some));
    }

    #[test]
    fn proper_prior_handles_singular_training_and_lag_decay() {
        let mut spec = bvar_example();
        spec.model.lags = 2;
        spec.model.intercept = false;
        spec.x = vec![0.; 6];
        spec.actuals = None;
        // One all-zero equation row contributes no coefficient information.
        let fit = bvar(&spec).unwrap();
        close(&fit.coefficients, &[0., 0., 0., 0., 0., 1., 0., 0.]);
        // No observed information, so the first grid value wins the
        // evidence tie. The independent prior diagonal uses scales 2 and
        // 5 at lag one, then twice those scales at lag two.
        assert_eq!(fit.tightness, 0.2);
        close(
            &fit.term_covariance,
            &[
                0.01, 0., 0., 0., 0., 0.0016, 0., 0., 0., 0., 0.0025, 0., 0., 0., 0., 0.0004,
            ],
        );
        close(&fit.covariance, &[2., 0., 0., 12.5]);
        spec.scales = None;
        assert!(bvar(&spec).is_err());
    }

    #[test]
    fn invalid_priors_shapes_and_budgets_are_rejected() {
        let mut spec = bvar_example();
        spec.tightness = vec![0.];
        assert!(bvar(&spec).is_err());
        spec.tightness = vec![0.3];
        spec.draws = usize::MAX;
        assert!(bvar(&spec).is_err());
        spec.draws = 2;
        spec.model.horizon = usize::MAX;
        spec.actuals = None;
        assert!(bvar(&spec).is_err());
        spec.model.horizon = 1;
        spec.x.pop();
        assert!(bvar(&spec).is_err());
    }

    #[test]
    fn handles_negative_and_mixed_sign_series_and_guards_qr_diagonals() {
        // Pure-Python Householder QR reference on mixed-sign series starting negative
        // with no intercept (R diagonal has negative entries [-30.94, -5.27, -30.30]).
        let spec = BvarSpec {
            model: VarSpec {
                names: vec!["growth".into(), "inflation".into()],
                lags: 1,
                intercept: false,
                horizon: 2,
            },
            x: vec![
                -1., -6., -2., 0., -3., -17., -3., 17., -5., -5., -6., -22., -7., -16.,
            ],
            own_lag: vec![0., 1.],
            tightness: vec![0.2, 0.5],
            decay: 1.,
            scales: Some(vec![2., 5.]),
            seed: 2026,
            draws: 32,
            retain_draws: false,
            actuals: None,
        };
        let fit = bvar(&spec).unwrap();
        assert_eq!(fit.tightness, 0.5);
        close(&fit.log_evidence, &[-51.0676512889111, -46.73151891024104]);
        close(
            &fit.coefficients,
            &[
                1.0528042118018195,
                -0.007855344663693066,
                2.2860724321275243,
                -0.1509646822868247,
            ],
        );
        close(
            &fit.covariance,
            &[
                3.9687039725898603,
                7.957820798457587,
                7.957820798457587,
                147.14608344512973,
            ],
        );
        close(
            &fit.term_covariance,
            &[
                0.012775381015554003,
                -0.0017026877396036813,
                -0.0017026877396036813,
                0.001044593705278332,
            ],
        );
        // Directly verify negative, zero, and non-finite diagonal handling.
        let neg = DMatrix::from_diagonal(&nalgebra::DVector::from_vec(vec![-2.0, 3.0]));
        close(&[log_abs_diag(&neg).unwrap()], &[elementary::log(6.0)]);
        let zero = DMatrix::from_diagonal(&nalgebra::DVector::from_vec(vec![0.0, 3.0]));
        assert!(matches!(log_abs_diag(&zero), Err(Error::Computation(_))));
        let nan = DMatrix::from_diagonal(&nalgebra::DVector::from_vec(vec![f64::NAN, 3.0]));
        assert!(matches!(log_abs_diag(&nan), Err(Error::Computation(_))));
        let inf = DMatrix::from_diagonal(&nalgebra::DVector::from_vec(vec![f64::INFINITY, 3.0]));
        assert!(matches!(log_abs_diag(&inf), Err(Error::Computation(_))));
    }
}
