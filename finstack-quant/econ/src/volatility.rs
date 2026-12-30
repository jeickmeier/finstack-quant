//! Conditional variance models with the innovation variance normalized to one.
//!
//! See [Bollerslev (1986)](https://doi.org/10.1016/0304-4076(86)90063-1)
//! [Glosten, Jagannathan and Runkle (1993)](https://doi.org/10.1111/j.1540-6261.1993.tb05128.x)
//! and [Nelson (1991)](https://doi.org/10.2307/2938260). We center absolute
//! shocks at their expectation under the selected distribution.

use crate::{
    check_workspace,
    optimize::minimize,
    regression::bootstrap::default_replications,
    scale::{center_scaled, pow2_exponent, scale_pow2, scaled_levels},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log, log1p},
        random::{Pcg64Rng, path_stream},
        special_functions::{
            logistic, softplus, student_t_inv_cdf, student_t_unit_variance_abs_moment,
            student_t_unit_variance_log_normalizer,
        },
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Upper bound on observations accepted by the GARCH likelihood estimator.
const MAX_GARCH_OBS: usize = 1_000_000;
/// Upper bound on horizon-by-path work for simulated variance forecasts.
const MAX_VARIANCE_FORECAST_WORK: usize = 100_000_000;

/// Variance recursion driven by the last standardized shock and variance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GarchModel {
    /// Stationary GARCH(1,1) in squared return units.
    #[default]
    Garch,
    /// GJR-GARCH(1,1,1) with separate squared-shock effects by sign.
    GjrGarch,
    /// EGARCH(1,1,1) with an asymmetric shock term and persistent log variance.
    Egarch,
}

/// Unit-variance shock density used for fitting and prediction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VolatilityDistribution {
    /// Gaussian shocks with zero mean and unit variance.
    #[default]
    Normal,
    /// Standardized Student t with estimated degrees of freedom in (2, 500].
    StudentT,
}

/// Location of the conditional return distribution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VolatilityMean {
    /// The supplied series has zero conditional mean.
    #[default]
    Zero,
    /// Estimate one common mean jointly with volatility.
    Constant,
}

/// Conditional likelihood model. Defaults to zero-mean Gaussian GARCH.
///
/// Use a fixed zero mean for centered innovations or estimate a constant
/// location with the variance dynamics. The shock distribution sets both
/// the likelihood and the absolute-shock centering term for EGARCH.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GarchSpec {
    /// First-order variance recursion, symmetric GARCH by default.
    pub model: GarchModel,
    /// Distribution of the independent standardized innovations.
    pub distribution: VolatilityDistribution,
    /// Fixed zero or estimated constant mean.
    pub mean: VolatilityMean,
}

/// Fitted conditional return distribution, in original observation units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GarchFit {
    /// Model used in the conditional likelihood.
    pub spec: GarchSpec,
    /// Number of observations including the initialization row.
    pub n_obs: usize,
    /// One-period expected return, zero for a fixed mean.
    pub mean: f64,
    /// Intercept in variance units for GARCH, in log variance for EGARCH.
    pub omega: f64,
    /// Coefficient on squared residuals or centered absolute standardized shocks.
    pub alpha: f64,
    /// Loading on lagged conditional variance or log variance.
    pub beta: f64,
    /// Extra squared-shock loading for negative residuals in GJR-GARCH,
    /// signed standardized shock loading for EGARCH, absent for GARCH.
    pub gamma: Option<f64>,
    /// Fitted Student-t degrees of freedom, absent for normal draws.
    pub nu: Option<f64>,
    /// Alpha plus beta for GARCH, plus gamma/2 in GJR, or beta for EGARCH.
    pub persistence: f64,
    /// Conditional variances at the observations, including the fixed initialization.
    pub variance: Vec<f64>,
    /// Mean-adjusted returns divided by conditional standard deviations.
    pub standardized_residuals: Vec<f64>,
    /// One-step conditional variance after the final observation.
    pub next_variance: f64,
    /// Sum of log densities in original units, conditional on the initial variance.
    pub log_likelihood: f64,
    /// Iterations of the best converged deterministic start.
    pub iterations: usize,
    /// Names of estimated parameters in standard-error order.
    pub names: Vec<String>,
    /// Model-based standard errors from observed information, absent near a
    /// boundary or if curvature is numerically unresolved.
    pub std_errors: Option<Vec<f64>>,
}

/// Settings shared by [`crate::volatility_forecast()`] and [`crate::dcc()`].
///
/// Horizon is always in observation periods. Both calls validate the path
/// count before choosing the analytic or simulated forecast. A single step
/// is exact in either API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolatilitySpec {
    /// Number of future one-period variances, at least one.
    pub horizon: usize,
    /// PCG seed, including zero, used for multi-step EGARCH or joint DCC paths.
    pub seed: u32,
    /// Requested independent paths, at least two even for analytic forecasts.
    /// Defaults to 999 when deserializing. See the result's `paths` for actual usage.
    #[serde(default = "default_replications")]
    pub simulations: usize,
}

/// Expected future conditional variances at fixed fitted coefficients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolatilityForecast {
    /// Horizon and random stream settings used for the forecast.
    pub spec: VolatilitySpec,
    /// Individual period variances starting one period after the fitted sample.
    pub variance: Vec<f64>,
    /// Square root of each expected variance, without annualization.
    pub volatility: Vec<f64>,
    /// Number of simulated paths, zero for analytic forecasts.
    pub paths: usize,
}

/// Conditional maximum likelihood for GARCH(1,1), GJR-GARCH or EGARCH(1,1,1).
///
/// Initialize the first conditional variance with the full sample second
/// moment about zero or the sample mean, according to the mean specification.
/// The initial value stays fixed during fitting. The GARCH equation is
/// `h' = omega + alpha * residual² + beta * h`. GJR adds `gamma * residual²`
/// when the residual is negative. Both shock slopes are nonnegative.
/// For EGARCH, with standardized
/// residual z, `log h' = omega + alpha (|z| - E|z|) + gamma z + beta log h`.
/// All models constrain persistence to [0, 1). The reported fit is the best
/// converged local optimum from deterministic starts. `Garch` and `Egarch`
/// optimize over the strictly interior stationary space only (a single face,
/// with positive `omega`, `alpha` and `beta` for `Garch`), whereas `GjrGarch`
/// also fits boundary faces with zero shock or lag coefficients and checks
/// feasible changes in the original slopes. Use data available
/// through the forecast origin only when fitting a historical forecast.
///
/// # Arguments
///
/// * `y` - Between 12 and 1,000,000 finite, nonconstant returns or
///   innovations from consecutive periods, oldest first, in common units
///   such as daily decimal returns. Fixed-zero-mean GARCH and GJR require
///   variation in squared shocks. For zero-mean GJR include both signs
///   before the last observation, which enters only the next update.
/// * `spec` - [`crate::GarchSpec`] selects the variance equation, innovation law
///   and treatment of the conditional mean. The default assumes zero-mean
///   Gaussian GARCH. Choose a constant mean to estimate it jointly. Student-t
///   shocks are scaled by `sqrt((nu - 2) / nu)` for unit variance.
///
/// # Returns
///
/// The fitted coefficients, one pre-update variance and standardized
/// residual per input, and the next variance in squared input units.
/// Near a boundary the fit can be available without standard errors.
/// Use [`crate::volatility_forecast()`] to extend the terminal state.
///
/// # Errors
///
/// Rejects insufficient or constant data, nonfinite values, constant
/// squared shocks in zero-mean GARCH, and oversized fits. A failure of
/// every start or unrepresentable output is a computation error.
///
/// # Examples
///
/// Fit daily decimal returns and request three daily variance forecasts.
///
/// ```
/// use finstack_quant_econ::{GarchSpec, VolatilitySpec, garch, volatility_forecast};
///
/// let returns = [
///     0.002, -0.001, 0.001, -0.003, 0.002, -0.002, 0.020, -0.015,
///     0.017, -0.019, 0.012, -0.010, 0.004, -0.003, 0.003, -0.002,
///     0.003, -0.002, 0.016, -0.013, 0.019, -0.016, 0.013, -0.010,
///     0.003, -0.005, 0.002, -0.002, 0.003, -0.002, 0.002, -0.003,
/// ];
/// let fit = garch(&returns, &GarchSpec::default())?;
/// let forecast = volatility_forecast(&fit, &VolatilitySpec {
///     horizon: 3, seed: 0, simulations: 999,
/// })?;
/// assert_eq!(forecast.variance.len(), 3);
/// assert_eq!(forecast.paths, 0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Bollerslev (1986), [Generalized autoregressive conditional heteroskedasticity](https://doi.org/10.1016/0304-4076(86)90063-1).
/// * Glosten, Jagannathan and Runkle (1993), [On the Relation between the Expected Value and the Volatility of the Nominal Excess Return on Stocks](https://doi.org/10.1111/j.1540-6261.1993.tb05128.x).
///   The asymmetric term applies to negative residuals.
/// * Nelson (1991), [Conditional Heteroskedasticity in Asset Returns: A New Approach](https://doi.org/10.2307/2938260).
///   Here the centering constant depends on the chosen shock law.
pub fn garch(y: &[f64], spec: &GarchSpec) -> Result<GarchFit> {
    let n = y.len();
    if n < 12
        || y.iter().any(|v| !v.is_finite())
        || y.iter()
            .all(|&v| v.partial_cmp(&y[0]) == Some(std::cmp::Ordering::Equal))
    {
        return Err(Error::Validation(
            "GARCH needs at least 12 finite, nonconstant observations".into(),
        ));
    }
    if spec.model != GarchModel::Egarch
        && spec.mean == VolatilityMean::Zero
        && y.iter().all(|v| v.abs().to_bits() == y[0].abs().to_bits())
    {
        return Err(Error::Validation(
            "Constant squared shocks cannot identify zero-mean GARCH dynamics".into(),
        ));
    }
    // Only shocks before the last return influence an in-sample variance.
    // For fixed zero mean the shock signs are known before optimization.
    if spec.model == GarchModel::GjrGarch
        && spec.mean == VolatilityMean::Zero
        && (!y[..n - 1].iter().any(|&v| v < 0.0) || !y[..n - 1].iter().any(|&v| v > 0.0))
    {
        return Err(Error::Validation(
            "GJR-GARCH requires positive and negative residuals".into(),
        ));
    }
    check_workspace(n.saturating_mul(4))?;
    if n > MAX_GARCH_OBS {
        return Err(Error::Validation(
            "GARCH likelihood work limit exceeded".into(),
        ));
    }
    let (scaled, location, exp) = match spec.mean {
        VolatilityMean::Zero => {
            let (s, u) = scaled_levels(y)?;
            (s, 0.0, pow2_exponent(u)?)
        }
        VolatilityMean::Constant => center_scaled(y)?,
    };
    if spec.model == GarchModel::Garch && spec.mean == VolatilityMean::Constant {
        let first_abs = scaled[0].abs();
        if scaled
            .iter()
            .all(|v| (v.abs() - first_abs).abs() <= 8.0 * f64::EPSILON * first_abs)
        {
            return Err(Error::Validation(
                "Constant squared centered shocks cannot identify GARCH dynamics".into(),
            ));
        }
    }
    let scaled_variance = neumaier_sum(scaled.iter().map(|&v| v * v))
        .map_err(|err| crate::map_core_numeric("GARCH initial variance overflowed", err))?
        / n as f64;
    let scaled_std = scaled_variance.sqrt();
    let two_exp = exp.checked_mul(2).ok_or_else(numeric)?;
    let sample_scale = SampleScale {
        variance: scaled_variance,
        two_exp,
        root: scale_pow2(scaled_std, exp),
        log_root: log(scaled_std) + f64::from(exp) * std::f64::consts::LN_2,
    };
    let initial_variance = sample_scale.unscale_variance(1.0);
    if !positive(scaled_variance)
        || !positive(sample_scale.root)
        || !positive(initial_variance)
        || !sample_scale.log_root.is_finite()
    {
        return Err(numeric());
    }
    let x: Vec<_> = scaled.iter().map(|&v| v / scaled_std).collect();
    let objective = |point: &[f64], face| {
        Parameters::on_face(point, spec, face)
            .and_then(|p| p.loss(&x))
            .unwrap_or(f64::INFINITY)
    };
    // For GJR, fit each face defined by setting any subset of the three
    // loadings to zero. An unrestricted softmax cannot reach those faces.
    let faces = if spec.model == GarchModel::GjrGarch {
        8
    } else {
        1
    };
    let best = (0..faces)
        .flat_map(|face| [false, true].map(|second| (face, second)))
        .filter_map(|(face, second)| {
            let fit = minimize(&start(spec, second), |point| objective(point, face)).ok()?;
            let p = Parameters::on_face(&fit.point, spec, face)?;
            if spec.model == GarchModel::GjrGarch && !p.feasible_optimum(&x, fit.value) {
                return None;
            }
            Some((fit, p, face))
        })
        .min_by(|a, b| a.0.value.total_cmp(&b.0.value))
        .ok_or_else(|| {
            Error::Computation("GARCH likelihood has no verified feasible optimum".into())
        })?;
    let (best, p, face) = best;
    // Only shocks before the last return influence an in-sample variance.
    if spec.model == GarchModel::GjrGarch
        && spec.mean == VolatilityMean::Constant
        && (!x[..n - 1].iter().any(|&v| v < p.mean) || !x[..n - 1].iter().any(|&v| v > p.mean))
    {
        return Err(Error::Validation(
            "GJR-GARCH requires positive and negative residuals".into(),
        ));
    }
    let mut variance = Vec::with_capacity(n);
    let mut standardized_residuals = Vec::with_capacity(n);
    let (loss, next) = p
        .likelihood(&x, |h, z| {
            variance.push(sample_scale.unscale_variance(h));
            standardized_residuals.push(z);
        })
        .ok_or_else(numeric)?;
    let log_likelihood = -loss - n as f64 * sample_scale.log_root;
    let next_variance = sample_scale.unscale_variance(next);
    let fitted_mean = p.mean * sample_scale.root + location;
    let omega = p.intercept(sample_scale);
    if variance.iter().any(|&v| !positive(v))
        || !positive(next_variance)
        || !log_likelihood.is_finite()
        || !fitted_mean.is_finite()
        || !omega.is_finite()
        || (spec.model != GarchModel::Egarch && omega <= 0.)
    {
        return Err(numeric());
    }
    let mut names = vec!["omega".to_string(), "alpha".into(), "beta".into()];
    if p.gamma.is_some() {
        names.push("gamma".into());
    }
    if spec.mean == VolatilityMean::Constant {
        names.push("mean".into());
    }
    if p.nu.is_some() {
        names.push("nu".into());
    }
    let std_errors = if face == 0 {
        information(&best.point, spec, sample_scale, n, |point| {
            objective(point, 0)
        })
    } else {
        None
    };
    Ok(GarchFit {
        spec: *spec,
        n_obs: n,
        mean: fitted_mean,
        omega,
        alpha: p.alpha,
        beta: p.beta,
        gamma: p.gamma,
        nu: p.nu,
        persistence: p.persistence(),
        variance,
        standardized_residuals,
        next_variance,
        log_likelihood,
        iterations: best.iterations,
        names,
        std_errors,
    })
}

fn positive(v: f64) -> bool {
    v > 0. && v.is_finite()
}

fn numeric() -> Error {
    Error::Computation("Conditional variance or likelihood outside the finite range".into())
}

#[derive(Clone, Copy)]
struct SampleScale {
    variance: f64,
    two_exp: i32,
    root: f64,
    log_root: f64,
}

impl SampleScale {
    fn unscale_variance(self, h: f64) -> f64 {
        scale_pow2(h * self.variance, self.two_exp)
    }
}

// Optimize in normalized units with unit initial variance. A softmax constrains
// alpha + beta; EGARCH needs only its lag coefficient bounded.
fn start(spec: &GarchSpec, second: bool) -> Vec<f64> {
    let mut point = match (spec.model, second) {
        (GarchModel::Garch, false) => vec![log(0.05), log(2.), log(17.)],
        (GarchModel::Garch, true) => vec![log(0.2), log(2.), log(2.)],
        (GarchModel::GjrGarch, false) => vec![log(0.05), 0., log(17.), log(3.)],
        (GarchModel::GjrGarch, true) => vec![log(0.2), log(3.), log(2.), 0.],
        (GarchModel::Egarch, false) => vec![0., 0.15, log(9.), -0.05],
        (GarchModel::Egarch, true) => vec![0., 0.4, 0., 0.05],
    };
    if spec.mean == VolatilityMean::Constant {
        point.push(0.);
    }
    if spec.distribution == VolatilityDistribution::StudentT {
        point.push(log(6. / 492.));
    }
    point
}

fn sigmoid(x: f64) -> f64 {
    logistic(x).unwrap_or(f64::NAN)
}

/// Probe nonnegative weights, including transfers between two coefficients
/// when increasing either alone would violate stationarity.
///
/// # Arguments
///
/// * `weights` - Estimated variance contributions with sum strictly below one.
/// * `loss` - Negative log likelihood per observation at the proposed optimum.
/// * `evaluate` - Same objective at a feasible perturbation. Missing values reject the fit.
pub(crate) fn simplex_optimum<const N: usize>(
    weights: [f64; N],
    loss: f64,
    evaluate: impl Fn([f64; N]) -> Option<f64>,
) -> bool {
    for from in 0..=N {
        let available = if from == N {
            (1. - weights.iter().sum::<f64>()) * 0.5
        } else {
            weights[from]
        };
        if available <= 0. {
            continue;
        }
        for to in 0..=N {
            if from == to {
                continue;
            }
            let step = available.min(1e-6);
            let mut probe = weights;
            if from < N {
                probe[from] -= step;
            }
            if to < N {
                probe[to] += step;
            }
            // For a full step, detect gains above 2e-6 per unit weight per date.
            if evaluate(probe).is_none_or(|v| v < loss - 2e-12) {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Copy)]
struct Parameters {
    model: GarchModel,
    omega: f64,
    alpha: f64,
    beta: f64,
    gamma: Option<f64>,
    mean: f64,
    nu: Option<f64>,
}

impl Parameters {
    fn fitted(fit: &GarchFit) -> Self {
        Self {
            model: fit.spec.model,
            omega: fit.omega,
            alpha: fit.alpha,
            beta: fit.beta,
            gamma: fit.gamma,
            mean: fit.mean,
            nu: fit.nu,
        }
    }

    fn on_face(point: &[f64], spec: &GarchSpec, face: usize) -> Option<Self> {
        let (omega, alpha, beta, gamma) = match spec.model {
            GarchModel::Garch => {
                let a = exp(point[1]);
                let b = exp(point[2]);
                (exp(point[0]), a / (1. + a + b), b / (1. + a + b), None)
            }
            GarchModel::GjrGarch => {
                // The two slopes are alpha and alpha + gamma. Symmetric
                // innovations put half the second moment on each sign.
                let positive = if face & 1 == 0 { exp(point[1]) } else { 0. };
                let lag = if face & 2 == 0 { exp(point[2]) } else { 0. };
                let negative = if face & 4 == 0 { exp(point[3]) } else { 0. };
                let total = 1. + lag + (positive + negative) * 0.5;
                let alpha = positive / total;
                (
                    exp(point[0]),
                    alpha,
                    lag / total,
                    Some(negative / total - alpha),
                )
            }
            GarchModel::Egarch => (point[0], point[1], sigmoid(point[2]), Some(point[3])),
        };
        let mean = match spec.mean {
            VolatilityMean::Zero => 0.,
            VolatilityMean::Constant => point[3 + usize::from(gamma.is_some())],
        };
        let nu = match spec.distribution {
            VolatilityDistribution::Normal => None,
            VolatilityDistribution::StudentT => Some(2. + 498. * sigmoid(*point.last()?)),
        };
        let p = Self {
            model: spec.model,
            omega,
            alpha,
            beta,
            gamma,
            mean,
            nu,
        };
        p.valid().then_some(p)
    }

    fn loss(&self, x: &[f64]) -> Option<f64> {
        self.likelihood(x, |_, _| {})
            .map(|(loss, _)| loss / x.len() as f64)
    }

    fn feasible_optimum(&self, x: &[f64], loss: f64) -> bool {
        // Omega is a variance divided by the fixed initial variance here.
        // Additive moves remain informative when exp(log_omega) is tiny.
        for delta in [1e-6, -self.omega.min(2e-6) * 0.5] {
            let probe = Self {
                omega: self.omega + delta,
                ..*self
            };
            if probe.loss(x).is_none_or(|v| v < loss - 2e-12) {
                return false;
            }
        }
        let negative = self.alpha + self.gamma.unwrap_or_default();
        simplex_optimum(
            [self.alpha * 0.5, negative * 0.5, self.beta],
            loss,
            |[positive, negative, beta]| {
                Self {
                    alpha: 2. * positive,
                    gamma: Some(2. * (negative - positive)),
                    beta,
                    ..*self
                }
                .loss(x)
            },
        )
    }

    fn valid(&self) -> bool {
        self.omega.is_finite()
            && self.mean.is_finite()
            && self.alpha.is_finite()
            && (0.0..1.0).contains(&self.beta)
            && self.nu.is_none_or(|nu| nu > 2. && nu <= 500.)
            && self.gamma.is_some() == (self.model != GarchModel::Garch)
            && self.gamma.is_none_or(f64::is_finite)
            && match self.model {
                GarchModel::Garch | GarchModel::GjrGarch => {
                    self.omega > 0.
                        && self.alpha >= 0.
                        && self.alpha + self.gamma.unwrap_or_default() >= 0.
                        && self.persistence() < 1.
                }
                GarchModel::Egarch => true,
            }
    }

    fn intercept(&self, scale: SampleScale) -> f64 {
        match self.model {
            GarchModel::Egarch => self.omega + (1. - self.beta) * (2. * scale.log_root),
            _ => scale.unscale_variance(self.omega),
        }
    }
    fn persistence(&self) -> f64 {
        if self.model == GarchModel::Egarch {
            self.beta
        } else {
            self.alpha + self.beta + 0.5 * self.gamma.unwrap_or_default()
        }
    }
    fn advance(&self, h: f64, z: f64, abs_mean: f64) -> f64 {
        let gamma = self.gamma.unwrap_or_default();
        match self.model {
            GarchModel::Egarch => {
                exp(self.omega + self.alpha * (z.abs() - abs_mean) + gamma * z + self.beta * log(h))
            }
            _ => {
                let slope = self.alpha + if z < 0. { gamma } else { 0. };
                self.omega + (slope * z * z + self.beta) * h
            }
        }
    }
    fn likelihood(&self, x: &[f64], mut record: impl FnMut(f64, f64)) -> Option<(f64, f64)> {
        let (normalizer, abs_mean) = density(self.nu)?;
        let mut total = NeumaierAccumulator::default();
        let mut h: f64 = 1.;
        for v in x {
            let z = (v - self.mean) / h.sqrt();
            let penalty = match self.nu {
                Some(nu) => {
                    let denom = nu - 2.;
                    let ratio = z.abs() / denom.sqrt();
                    let quad = if ratio.is_finite() && ratio < 1e140 {
                        log1p(ratio * ratio)
                    } else {
                        softplus(2. * log(z.abs()) - log(denom)).ok()?
                    };
                    (nu + 1.) * quad
                }
                None => z * z,
            };
            total.add(log(h) + penalty).ok()?;
            record(h, z);
            h = self.advance(h, z, abs_mean);
            if !positive(h) {
                return None;
            }
        }
        let loss = 0.5 * total.get_total().ok()? + normalizer * x.len() as f64;
        loss.is_finite().then_some((loss, h))
    }
}

impl GarchFit {
    // Advance a fitted marginal using one jointly drawn or observed shock.
    pub(crate) fn advance(&self, variance: f64, z: f64) -> Result<f64> {
        let abs_mean = if self.spec.model == GarchModel::Egarch {
            density(self.nu).ok_or_else(numeric)?.1
        } else {
            0.
        };
        let next = Parameters::fitted(self).advance(variance, z, abs_mean);
        positive(next).then_some(next).ok_or_else(numeric)
    }
}

// Negative log density at zero and mean absolute standardized innovation.
fn density(nu: Option<f64>) -> Option<(f64, f64)> {
    if let Some(nu) = nu {
        let neg_log_norm = -student_t_unit_variance_log_normalizer(nu).ok()?;
        let abs_mean = student_t_unit_variance_abs_moment(nu).ok()?;
        Some((neg_log_norm, abs_mean))
    } else {
        Some((0.5 * log(TAU), (2. / PI).sqrt()))
    }
}

// Delta method from the observed Hessian in optimizer coordinates. Keep
// the affine change of log-variance intercept in the Jacobian.
fn information(
    point: &[f64],
    spec: &GarchSpec,
    scale: SampleScale,
    n: usize,
    objective: impl Fn(&[f64]) -> f64,
) -> Option<Vec<f64>> {
    let export = |v: &[f64]| -> Option<Vec<f64>> {
        let p = Parameters::on_face(v, spec, 0)?;
        if p.beta < 1e-6
            || p.persistence() > 1. - 1e-6
            || p.model != GarchModel::Egarch
                && (p.alpha < 1e-6 || p.alpha + p.gamma.unwrap_or_default() < 1e-6)
            || p.nu.is_some_and(|nu| !(2.0001..499.99).contains(&nu))
        {
            return None;
        }
        let mut values = vec![p.intercept(scale), p.alpha, p.beta];
        values.extend(p.gamma);
        if spec.mean == VolatilityMean::Constant {
            values.push(p.mean * scale.root);
        }
        values.extend(p.nu);
        Some(values)
    };
    let k = point.len();
    let mut hessian = DMatrix::zeros(k, k);
    let mut jac = DMatrix::zeros(k, k);
    let mut v = point.to_vec();
    let base = objective(point);
    let delta = 1e-4;
    for i in 0..k {
        v[i] = point[i] + delta;
        let plus = objective(&v);
        let upper = export(&v)?;
        v[i] = point[i] - delta;
        let minus = objective(&v);
        let lower = export(&v)?;
        v[i] = point[i];
        hessian[(i, i)] = (plus - base + minus - base) / (delta * delta);
        for j in 0..k {
            jac[(j, i)] = (upper[j] - lower[j]) / (2. * delta);
        }
        for j in 0..i {
            let mut diff = 0.;
            for sign in [-1., 1.] {
                v[i] = point[i] + sign * delta;
                v[j] = point[j] + delta;
                let high = objective(&v);
                v[j] = point[j] - delta;
                diff += sign * (high - objective(&v));
            }
            v[i] = point[i];
            v[j] = point[j];
            let cross = diff / (4. * delta * delta);
            hessian[(i, j)] = cross;
            hessian[(j, i)] = cross;
        }
    }
    if hessian.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let chol = hessian.cholesky()?;
    let covariance = &jac * chol.solve(&jac.transpose()) / (n as f64);
    let se: Vec<_> = covariance.diagonal().iter().map(|v| v.sqrt()).collect();
    se.iter().all(|v| positive(*v)).then_some(se)
}

/// Forecast one-period variance and volatility at successive future dates.
///
/// GARCH and GJR use analytic expectation recursion. EGARCH uses the exact first
/// variance and simulates later variances with the specified PCG seed.
/// For Student-t shocks the expectation of the exponential shock term
/// diverges if alpha + |gamma| is positive. Such a model only supports a
/// one-step variance forecast.
///
/// # Arguments
///
/// * `fit` - The complete [`crate::GarchFit`] from [`crate::garch()`], including
///   one variance and standardized residual per fitted observation. Keep
///   the original units and fitted shock law. The last shock and variance
///   must reproduce the stored next variance under those coefficients.
/// * `spec` - [`crate::VolatilitySpec`] specifies a positive horizon in observation
///   periods, at least two requested paths and a PCG seed, which may be zero.
///   Only multi-step EGARCH draws paths. The path count defaults to 999
///   when omitted in serialized input.
///
/// # Returns
///
/// One expected conditional variance per future period and its square root
/// in the original return units. These are individual periods starting at
/// horizon one, without accumulation or annualization. See [`crate::garch()`]
/// for a complete example.
///
/// # Errors
///
/// Rejects invalid or incompatible model parameters, inconsistent terminal
/// states, a nonpositive horizon, undefined moments, excessive work or
/// memory, and forecasts outside the finite range.
///
/// # Examples
///
/// Request one exact variance forecast with a zero seed.
///
/// ```
/// use finstack_quant_econ::{GarchSpec, VolatilitySpec, garch, volatility_forecast};
///
/// let fit = garch(&[
///     0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0,
///     0.4, -0.3, 0.3, -0.2, 0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0,
///     0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
/// ], &GarchSpec::default())?;
/// let forecast = volatility_forecast(&fit, &VolatilitySpec {
///     horizon: 1, simulations: 2, seed: 0,
/// })?;
/// assert_eq!(forecast.volatility.len(), 1);
/// assert_eq!(forecast.paths, 0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Bollerslev (1986), [Generalized autoregressive conditional heteroskedasticity](https://doi.org/10.1016/0304-4076(86)90063-1).
///   The linear variance equation permits analytic multi-step expectations.
/// * Nelson (1991), [Conditional Heteroskedasticity in Asset Returns: A New Approach](https://doi.org/10.2307/2938260).
///   This forecast averages simulated variances for later EGARCH horizons.
pub fn volatility_forecast(fit: &GarchFit, spec: &VolatilitySpec) -> Result<VolatilityForecast> {
    let p = Parameters::fitted(fit);
    if !p.valid()
        || p.nu.is_some() != (fit.spec.distribution == VolatilityDistribution::StudentT)
        || fit.spec.mean == VolatilityMean::Zero && p.mean != 0.
        || fit.n_obs < 12
        || fit.variance.len() != fit.n_obs
        || fit.standardized_residuals.len() != fit.n_obs
        || !positive(fit.next_variance)
        || fit.variance.iter().any(|&h| !positive(h))
        || fit.standardized_residuals.iter().any(|z| !z.is_finite())
        || spec.horizon == 0
        || spec.simulations < 2
    {
        return Err(Error::Validation(
            "Invalid GARCH fit, forecast horizon or simulations".into(),
        ));
    }
    let (_, abs_mean) = density(p.nu).ok_or_else(numeric)?;
    let last = fit.n_obs - 1;
    let next = p.advance(
        fit.variance[last],
        fit.standardized_residuals[last],
        abs_mean,
    );
    if !positive(next) || (next - fit.next_variance).abs() > 1e-8 * next {
        return Err(Error::Validation(
            "GARCH terminal variance disagrees with fitted coefficients".into(),
        ));
    }
    let paths = if let Some(gamma) = p.gamma
        && p.model == GarchModel::Egarch
        && spec.horizon > 1
    {
        if p.nu.is_some() && p.alpha + gamma.abs() > 0. {
            return Err(Error::Validation(
                "Multi-step Student-t EGARCH variance is infinite for these shock loadings".into(),
            ));
        }
        spec.simulations
    } else {
        0
    };
    if spec.horizon.saturating_mul(paths.max(1)) > MAX_VARIANCE_FORECAST_WORK {
        return Err(Error::Validation(
            "Variance forecast exceeds work budget".into(),
        ));
    }
    check_workspace(spec.horizon.saturating_mul(3))?;
    let mut variance = vec![0.; spec.horizon];
    variance[0] = fit.next_variance;
    if paths == 0 {
        for i in 1..spec.horizon {
            variance[i] = p.omega + p.persistence() * variance[i - 1];
        }
    } else {
        let mut accumulators = vec![NeumaierAccumulator::new(); spec.horizon - 1];
        let lo = f64::EPSILON * 0.5;
        let hi = 1.0 - lo;
        for path in 0..paths {
            let mut rng = Pcg64Rng::new(u64::from(spec.seed), path_stream(path as u64));
            let mut h = fit.next_variance;
            for acc in &mut accumulators {
                let z = if let Some(nu) = p.nu {
                    let u = rng.uniform().clamp(lo, hi);
                    student_t_inv_cdf(u, nu).map_err(|err| {
                        crate::map_core_numeric("EGARCH Student-t shock quantile failed", err)
                    })? * ((nu - 2.) / nu).sqrt()
                } else {
                    rng.normal(0., 1.)?
                };
                h = p.advance(h, z, abs_mean);
                if !positive(h) {
                    return Err(numeric());
                }
                acc.add(h).map_err(|err| {
                    crate::map_core_numeric("EGARCH variance forecast sum overflowed", err)
                })?;
            }
        }
        for (v, acc) in variance[1..].iter_mut().zip(accumulators) {
            *v = acc.get_total().map_err(|err| {
                crate::map_core_numeric("EGARCH variance forecast sum overflowed", err)
            })? / paths as f64;
        }
    }
    if variance.iter().any(|&v| !positive(v)) {
        return Err(numeric());
    }
    let volatility = variance.iter().map(|v| v.sqrt()).collect();
    Ok(VolatilityForecast {
        spec: *spec,
        variance,
        volatility,
        paths,
    })
}
