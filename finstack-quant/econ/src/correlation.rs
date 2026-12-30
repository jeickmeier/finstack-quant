//! Scalar dynamic conditional correlation. See [Engle (2002), section 4](https://doi.org/10.1198/073500102288618487).
//! Estimate the marginal distributions first. The second stage uses the
//! Gaussian correlation quasi-likelihood on standardized residuals.

use crate::{
    GarchFit, GarchSpec, VolatilityDistribution, VolatilitySpec, check_names, check_workspace,
    checks::map_core_numeric, garch, optimize::minimize, volatility::simplex_optimum,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{covariance_pair_correlation, sample_and_ledoit_wolf_covariance},
        random::{Pcg64Rng, path_stream},
        special_functions::student_t_inv_cdf,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Upper bound on estimation, forecast and holdout work for scalar DCC models.
const MAX_DCC_WORK: usize = 100_000_000;

/// Compare fixed-parameter, updating one-step forecasts on later returns.
///
/// Reserve a positive trailing sample. Its length determines the training
/// cutoff independently of the forecast horizon. Each holdout observation
/// updates the states only after the corresponding forecast is scored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccEvaluationSpec {
    /// Positive count of final rows excluded from every fitted parameter and initial state.
    pub holdout: usize,
    /// Weight of the prior EWMA covariance, strictly between zero and one.
    pub decay: f64,
}

/// Dated panel of decimal returns with one common period length.
///
/// Defaults to dynamic correlation. To compare models out of sample, reserve
/// trailing rows with `evaluation`. The forecast origin then moves back to
/// the last training row, independently of the requested horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccSpec {
    /// Distinct asset labels, in column order. At least two.
    pub names: Vec<String>,
    /// Nonempty period label such as monthly. No annualization is applied.
    pub frequency: String,
    /// Consecutive increasing period ordinals, including any held-out observations.
    pub periods: Vec<i32>,
    /// One row per period, one finite simple decimal return per asset.
    pub returns: Vec<Vec<f64>>,
    /// Common specification fitted separately to each column.
    pub marginal: GarchSpec,
    /// Set true for constant correlation (both dynamic coefficients fixed to zero).
    /// Defaults to false. Constant correlation still permits changing marginal variances.
    #[serde(default)]
    pub constant: bool,
    /// Apply Aielli's corrected innovation and parameter-dependent correlation target.
    /// Defaults to false and cannot be combined with constant correlation.
    #[serde(default)]
    pub corrected: bool,
    /// Positive horizon and at least two requested paths. A zero PCG seed is valid.
    /// One step uses zero paths. Longer horizons require Gaussian margins.
    pub forecast: VolatilitySpec,
    /// Exclude and score a trailing panel. Omit to fit through the last return.
    pub evaluation: Option<DccEvaluationSpec>,
}

/// One-period conditional covariance in the filtered history or forecast path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccForecast {
    /// Target period ordinal. Forecasts begin after the final training date.
    pub period: i32,
    /// Row-major asset covariance in squared decimal return units.
    pub covariance: Vec<f64>,
    /// Correlation implied by the expected covariance, in the same row-major order.
    pub correlation: Vec<f64>,
}

/// One-period loss against the same observed, mean-adjusted return vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccLoss {
    /// Average over assets of log variance plus squared innovation divided by variance.
    pub qlike: f64,
    /// Joint Gaussian negative log density, including the normalizing constant.
    pub negative_log_score: f64,
}

/// Matched one-step losses. Lower is better for both scoring rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccScores {
    /// Target period ordinal for this one-step holdout comparison.
    pub period: i32,
    /// Fitted CCC or DCC losses, computed before updating with this period's return.
    pub model: DccLoss,
    /// Inclusive central 95% interval hits under each fitted marginal, in asset order.
    pub covered_95: Vec<bool>,
    /// Frobenius norm of the one-step covariance change divided by the previous
    /// forecast's norm. Absent for the first held-out observation.
    pub covariance_change: Option<f64>,
    /// Demeaned historical covariance over the preceding training-length window, divisor N.
    pub historical: DccLoss,
    /// EWMA initialized at the training covariance, then updated on each realized innovation.
    pub ewma: DccLoss,
    /// Rolling Ledoit–Wolf shrinkage toward a scaled identity, using the historical window.
    pub shrinkage: DccLoss,
}

/// Two-stage marginal and correlation estimates and dated covariance predictions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DccFit {
    /// Asset order in every marginal vector and matrix.
    pub names: Vec<String>,
    /// Input frequency label shared by training, forecast and holdout periods.
    pub frequency: String,
    /// Final training period, excluding the complete holdout.
    pub origin: i32,
    /// Fitted univariate volatility models in asset order.
    pub margins: Vec<GarchFit>,
    /// Weight on the previous standardized innovation outer product.
    pub alpha: f64,
    /// Weight on the previous unnormalized conditional covariance.
    pub beta: f64,
    /// Sum of correlation shock and lag loadings, strictly below one.
    pub persistence: f64,
    /// True for corrected dynamic conditional correlation.
    pub corrected: bool,
    /// Initial state and recursion target, row-major. Standardized second moments
    /// for CCC and DCC, normalized corrected second moments for corrected DCC.
    pub target: Vec<f64>,
    /// Covariances and correlations before each training return's update. Fitted
    /// parameters and the target use the full training prefix. Holdout rows are excluded.
    pub history: Vec<DccForecast>,
    /// Gaussian correlation log likelihood relative to independent margins.
    pub correlation_log_likelihood: f64,
    /// Iterations for the best converged deterministic start, zero for CCC.
    pub iterations: usize,
    /// Number of simulated paths beyond the analytic one-step forecast, zero at horizon one.
    pub paths: usize,
    /// One covariance per future period, with no future realizations incorporated.
    pub forecasts: Vec<DccForecast>,
    /// Chronological one-step comparison, empty if no holdout was requested.
    pub scores: Vec<DccScores>,
}

fn invalid() -> Error {
    Error::Validation("Correlation estimation requires finite, positive definite matrices".into())
}

pub(crate) fn to_correlation(q: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    let k = q.nrows();
    if k != q.ncols() || q.iter().any(|v| !v.is_finite()) {
        return Err(invalid());
    }
    let mut r = DMatrix::zeros(k, k);
    for i in 0..k {
        let diag = q[(i, i)];
        if diag <= 0.0 {
            return Err(invalid());
        }
        r[(i, i)] = 1.0;
        for j in 0..i {
            let sym_tol = 1e-10 * (diag.max(q[(j, j)]));
            if (q[(i, j)] - q[(j, i)]).abs() > sym_tol {
                return Err(invalid());
            }
            let rho = covariance_pair_correlation(q[(i, j)], diag, q[(j, j)])
                .map_err(|_| invalid())?
                .ok_or_else(invalid)?;
            r[(i, j)] = rho;
            r[(j, i)] = rho;
        }
    }
    Ok(r)
}

pub(crate) fn positive_definite(
    x: &DMatrix<f64>,
) -> Result<nalgebra::linalg::Cholesky<f64, nalgebra::Dyn>> {
    let k = x.nrows();
    if k != x.ncols() || x.iter().any(|v| !v.is_finite()) {
        return Err(invalid());
    }
    for i in 0..k {
        if x[(i, i)] <= 0.0 {
            return Err(invalid());
        }
    }
    let factor = x.clone().cholesky().ok_or_else(invalid)?;
    // A rounded pivot on a duplicated asset may be positive by a few ulps.
    // Compare pivot / sqrt(A_ii) against sqrt(tolerance) so extreme scales never overflow or underflow.
    let tol_root = (16. * k as f64 * f64::EPSILON).sqrt();
    for i in 0..k {
        let pivot = factor.l_dirty()[(i, i)];
        let ratio = pivot / x[(i, i)].sqrt();
        if !pivot.is_finite() || !ratio.is_finite() || ratio <= tol_root {
            return Err(invalid());
        }
    }
    Ok(factor)
}

// Half the Gaussian deviance excluding its normalizing constant.
fn loss(matrix: &DMatrix<f64>, z: &DVector<f64>) -> Result<f64> {
    let chol = positive_definite(matrix)?;
    // Use the same log implementation on native and WASM. The likelihood
    // gradient is a small difference of these sums.
    let log_root = neumaier_sum((0..z.len()).map(|i| elementary::log(chol.l_dirty()[(i, i)])))
        .map_err(|err| map_core_numeric("DCC log-determinant sum overflowed", err))?;
    let value = log_root + 0.5 * z.dot(&chol.solve(z));
    value.is_finite().then_some(value).ok_or_else(invalid)
}

struct Equation {
    target: DMatrix<f64>,
    alpha: f64,
    beta: f64,
    corrected: bool,
}

impl Equation {
    // Aielli (2013). With the target diagonal fixed at one, the diagonal
    // path is autonomous. Recompute the transformed moment at each trial.
    fn new(
        z: &DMatrix<f64>,
        target: &DMatrix<f64>,
        alpha: f64,
        beta: f64,
        corrected: bool,
    ) -> Result<Self> {
        let target = if corrected {
            let mut transformed = z.clone();
            let mut diagonal = DVector::<f64>::from_element(z.nrows(), 1.);
            for mut row in transformed.column_iter_mut() {
                for (v, q) in row.iter_mut().zip(diagonal.iter_mut()) {
                    *v *= q.sqrt();
                    *q = (1. - alpha - beta) + beta * *q + alpha * (*v * *v);
                }
            }
            let s = to_correlation(&(&transformed * transformed.transpose()))?;
            positive_definite(&s)?;
            s
        } else {
            target.clone()
        };
        Ok(Self {
            target,
            alpha,
            beta,
            corrected,
        })
    }

    fn update(&self, q: &mut DMatrix<f64>, innovation: &DVector<f64>) {
        let adjusted = self
            .corrected
            .then(|| DVector::from_fn(q.nrows(), |i, _| q[(i, i)].sqrt() * innovation[i]));
        let innovation = adjusted.as_ref().unwrap_or(innovation);
        let weight = 1. - self.alpha - self.beta;
        for j in 0..q.ncols() {
            for i in 0..=j {
                let value = weight * self.target[(i, j)]
                    + self.beta * q[(i, j)]
                    + self.alpha * (innovation[i] * innovation[j]);
                q[(i, j)] = value;
                q[(j, i)] = value;
            }
        }
    }

    fn filter(&self, z: &DMatrix<f64>) -> Result<(f64, DMatrix<f64>)> {
        self.filter_with(z, |_, _| Ok(()))
    }

    fn filter_with(
        &self,
        z: &DMatrix<f64>,
        mut record: impl FnMut(usize, &DMatrix<f64>) -> Result<()>,
    ) -> Result<(f64, DMatrix<f64>)> {
        let mut q = self.target.clone();
        let mut sum = NeumaierAccumulator::default();
        for (t, obs) in z.column_iter().enumerate() {
            let shock = obs.into_owned();
            let r = to_correlation(&q)?;
            sum.add(0.5 * shock.norm_squared() - loss(&r, &shock)?)?;
            record(t, &r)?;
            self.update(&mut q, &shock);
        }
        Ok((sum.get_total()?, q))
    }

    fn estimate(z: &DMatrix<f64>, constant: bool, corrected: bool) -> Result<(Self, usize)> {
        let target = (z * z.transpose()) / z.ncols() as f64;
        positive_definite(&target)?;
        if constant {
            return Ok((
                Self {
                    target,
                    alpha: 0.,
                    beta: 0.,
                    corrected: false,
                },
                0,
            ));
        }
        let equation = |x: &[f64]| {
            let a = elementary::exp(x[0]);
            let b = x.get(1).map_or(0., |&v| elementary::exp(v));
            let alpha = a / (1. + a + b);
            let beta = b / (1. + a + b);
            if alpha + beta < 1. {
                Self::new(z, &target, alpha, beta, corrected).ok()
            } else {
                None
            }
        };
        let objective = |x: &[f64]| {
            equation(x)
                .and_then(|eq| eq.filter(z).ok())
                .map_or(f64::INFINITY, |(ll, _)| -ll / z.ncols() as f64)
        };
        // At alpha=0 the path is constant for every beta. Test that
        // representative and refit beta=0 as well as the interior.
        let starts: [&[f64]; 3] = [&[0., 3.], &[-1., 0.], &[-1.]];
        let constant = Self::new(z, &target, 0., 0., corrected)?;
        let loss = -constant.filter(z)?.0 / z.ncols() as f64;
        let fits = starts.into_iter().filter_map(|start| {
            let fit = minimize(start, objective).ok()?;
            Some((equation(&fit.point)?, fit.iterations, fit.value))
        });
        std::iter::once((constant, 0, loss))
            .chain(fits)
            .filter(|(eq, _, cost)| {
                simplex_optimum([eq.alpha, eq.beta], *cost, |[alpha, beta]| {
                    let probe = Self::new(z, &target, alpha, beta, corrected).ok()?;
                    probe.filter(z).ok().map(|(ll, _)| -ll / z.ncols() as f64)
                })
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(eq, iterations, _)| (eq, iterations))
            .ok_or_else(|| {
                Error::Computation("DCC likelihood has no verified feasible optimum".into())
            })
    }
}

#[derive(Clone)]
struct State {
    q: DMatrix<f64>,
    h: DVector<f64>,
}

impl State {
    fn covariance(&self) -> Result<DMatrix<f64>> {
        if self.h.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(invalid());
        }
        let sd = self.h.map(f64::sqrt);
        Ok(to_correlation(&self.q)?.component_mul(&(&sd * sd.transpose())))
    }

    fn update(&mut self, eq: &Equation, margins: &[GarchFit], shock: &DVector<f64>) -> Result<()> {
        eq.update(&mut self.q, shock);
        for (i, fit) in margins.iter().enumerate() {
            self.h[i] = fit.advance(self.h[i], shock[i])?;
        }
        Ok(())
    }

    fn forecast(
        &self,
        eq: &Equation,
        margins: &[GarchFit],
        forecast: &VolatilitySpec,
        origin: i32,
    ) -> Result<Vec<DccForecast>> {
        let k = margins.len();
        let mut expected = vec![DMatrix::zeros(k, k); forecast.horizon];
        expected[0] = self.covariance()?;
        if forecast.horizon > 1 {
            let map_sum = |err| map_core_numeric("DCC forecast covariance sum overflowed", err);
            let mut accumulators =
                vec![vec![NeumaierAccumulator::new(); k * k]; forecast.horizon - 1];
            let sim_scale = forecast.simulations as f64;
            for path in 0..forecast.simulations {
                let mut rng = Pcg64Rng::new(u64::from(forecast.seed), path_stream(path as u64));
                let mut state = self.clone();
                let mut draws = DVector::zeros(k);
                for step in &mut accumulators {
                    for value in draws.iter_mut() {
                        *value = rng.normal(0., 1.)?;
                    }
                    let shock = positive_definite(&to_correlation(&state.q)?)?.l() * &draws;
                    state.update(eq, margins, &shock)?;
                    let cov = state.covariance()?;
                    for (acc, &value) in step.iter_mut().zip(cov.as_slice()) {
                        acc.add(value / sim_scale).map_err(map_sum)?;
                    }
                }
            }
            for (dest, step) in expected[1..].iter_mut().zip(accumulators) {
                let values = step
                    .into_iter()
                    .map(|acc| acc.get_total().map_err(map_sum))
                    .collect::<Result<Vec<_>>>()?;
                *dest = DMatrix::from_vec(k, k, values);
            }
        }
        expected
            .into_iter()
            .enumerate()
            .map(|(i, covariance)| {
                positive_definite(&covariance)?;
                // Symmetric matrices have identical row- and column-major serialization.
                let correlation = to_correlation(&covariance)?.as_slice().to_vec();
                Ok(DccForecast {
                    period: origin + (i + 1) as i32,
                    covariance: covariance.as_slice().to_vec(),
                    correlation,
                })
            })
            .collect()
    }
}

fn score(covariance: &DMatrix<f64>, error: &DVector<f64>) -> Result<DccLoss> {
    let deviance = loss(covariance, error)?;
    let mut sum = NeumaierAccumulator::default();
    for (&h, &e) in covariance.diagonal().iter().zip(error.iter()) {
        if !h.is_finite() || h <= 0.0 {
            return Err(invalid());
        }
        let term = elementary::log(h) + (e * e) / h;
        if !term.is_finite() {
            return Err(invalid());
        }
        sum.add(term)?;
    }
    Ok(DccLoss {
        qlike: sum.get_total()? / error.len() as f64,
        negative_log_score: deviance
            + 0.5 * error.len() as f64 * elementary::log(std::f64::consts::TAU),
    })
}

fn evaluate(
    spec: &DccSpec,
    eval: &DccEvaluationSpec,
    eq: &Equation,
    margins: &[GarchFit],
    mut state: State,
) -> Result<Vec<DccScores>> {
    let n = spec.returns.len() - eval.holdout;
    let k = margins.len();
    let mut ewma = DMatrix::zeros(k, k);
    let mut scores = Vec::with_capacity(eval.holdout);
    let mut previous: Option<DMatrix<f64>> = None;
    let critical: Vec<_> = margins
        .iter()
        .map(|fit| match fit.nu {
            Some(nu) => Ok(student_t_inv_cdf(0.975, nu)? * ((nu - 2.) / nu).sqrt()),
            None => crate::normal_critical(0.95),
        })
        .collect::<Result<_>>()?;
    for i in n..spec.returns.len() {
        let rows: Vec<_> = spec.returns[i - n..i].iter().flatten().copied().collect();
        let (historical_flat, shrunk) = sample_and_ledoit_wolf_covariance(&rows, n, k)?;
        let historical = DMatrix::from_row_slice(k, k, &historical_flat);
        if i == n {
            ewma.copy_from(&historical);
        }
        let error = DVector::from_fn(k, |j, _| spec.returns[i][j] - margins[j].mean);
        let shock = error.component_div(&state.h.map(f64::sqrt));
        let covariance = state.covariance()?;
        let covariance_change = previous.as_ref().map(|prior| {
            let norm = |m: &DMatrix<f64>| m.iter().fold(0_f64, |acc, &v| elementary::hypot(acc, v));
            norm(&(&covariance - prior)) / norm(prior)
        });
        if covariance_change.is_some_and(|value| !value.is_finite()) {
            return Err(invalid());
        }
        scores.push(DccScores {
            period: spec.periods[i],
            model: score(&covariance, &error)?,
            covered_95: shock
                .iter()
                .zip(&critical)
                .map(|(z, &c)| z.abs() <= c)
                .collect(),
            covariance_change,
            historical: score(&historical, &error)?,
            ewma: score(&ewma, &error)?,
            shrinkage: score(&DMatrix::from_row_slice(k, k, &shrunk.covariance), &error)?,
        });
        previous = Some(covariance);
        ewma.ger(1. - eval.decay, &error, &error, eval.decay);
        state.update(eq, margins, &shock)?;
    }
    Ok(scores)
}

/// Estimate constant, dynamic or corrected dynamic conditional correlations.
///
/// Target the training second moment of the standardized marginal shocks.
/// The recursion is `Q' = (1-a-b) target + a zz' + b Q`, with nonnegative
/// weights and `a+b<1`. Normalize Q to correlation before scaling by marginal
/// volatilities. For [corrected DCC](https://doi.org/10.1080/07350015.2013.771027)
/// scale shocks by the current square roots of Q's diagonal before updating
/// and normalize their sample second moments to obtain the trial target.
/// One step is exact. Later steps average conditional covariances
/// along joint Gaussian paths. The optional holdout scores condition on
/// earlier realized returns without re-estimating parameters or revising
/// the original forecasts.
///
/// # Arguments
///
/// * `spec` - [`crate::DccSpec`] with at least two assets and one row of finite
///   simple decimal returns per consecutive period, in `names` order. After
///   any trailing holdout, retain at least twelve training rows and more
///   rows than assets. The marginal model is fitted separately per column.
///   Leave both flags false for ordinary DCC, or select `constant` or
///   `corrected` exclusively. Request at least one forecast period and
///   two paths. Horizons beyond one require Gaussian margins.
///
/// # Returns
///
/// Training history, fixed-origin forecasts and any rolling one-step
/// holdout scores are separate sequences. Forecasts begin at `origin + 1`
/// even with a holdout. Each covariance or correlation contains a square
/// matrix flattened by row in asset order. At longer horizons, correlation
/// is derived from the averaged covariance.
///
/// # Errors
///
/// Rejects invalid timing, nonfinite data, singular matrices, infeasible
/// horizons, unsupported multi-step Student-t margins or excessive work.
/// Returns a calculation error if a required likelihood does not converge.
///
/// # Examples
///
/// Reserve three observations for comparison with the fixed-origin forecast.
///
/// ```
/// use finstack_quant_econ::{DccEvaluationSpec, DccSpec, GarchSpec, VolatilitySpec, dcc};
///
/// let fit = dcc(&DccSpec {
///     names: vec!["credit".into(), "stocks".into()],
///     frequency: "monthly".into(),
///     periods: (1..=24).collect(),
///     returns: vec![
///         vec![0.02, 0.01], vec![0.01, 0.02], vec![-0.02, -0.03], vec![0.04, 0.02],
///         vec![0.03, 0.02], vec![0.05, 0.03], vec![0.02, 0.02], vec![0.01, 0.01],
///         vec![-0.03, 0.02], vec![-0.04, 0.05], vec![0.01, -0.01], vec![0.03, -0.01],
///         vec![-0.02, 0.03], vec![0.02, -0.01], vec![0.01, -0.01], vec![-0.01, 0.01],
///         vec![0.05, -0.04], vec![-0.02, -0.01], vec![0.02, 0.03], vec![0.01, 0.01],
///         vec![-0.02, -0.02], vec![0.05, 0.03], vec![0.04, 0.02], vec![0.03, -0.01],
///     ],
///     marginal: GarchSpec::default(),
///     constant: false, corrected: false,
///     forecast: VolatilitySpec { horizon: 1, seed: 0, simulations: 99 },
///     evaluation: Some(DccEvaluationSpec { holdout: 3, decay: 0.94 }),
/// })?;
/// assert_eq!(fit.origin, 21);
/// assert_eq!(fit.scores.len(), 3);
/// assert_eq!(fit.paths, 0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle (2002), [Dynamic Conditional Correlation: A Simple Class of Multivariate Generalized Autoregressive Conditional Heteroskedasticity Models](https://doi.org/10.1198/073500102288618487).
/// * Aielli (2013), [Dynamic Conditional Correlation: On Properties and Estimation](https://doi.org/10.1080/07350015.2013.771027).
///   Select `corrected` for the scaled shock and updated targeting convention.
pub fn dcc(spec: &DccSpec) -> Result<DccFit> {
    let k = spec.names.len();
    let total = spec.returns.len();
    let holdout = spec.evaluation.as_ref().map_or(0, |e| e.holdout);
    let n = total.saturating_sub(holdout);
    let horizon = spec.forecast.horizon;
    if spec.corrected && spec.constant {
        return Err(Error::Validation(
            "DCC constant and corrected flags are mutually exclusive".into(),
        ));
    }
    if k < 2
        || n < 12
        || n <= k
        || spec.frequency.trim().is_empty()
        || spec.periods.len() != total
        || spec
            .periods
            .windows(2)
            .any(|t| t[0].checked_add(1) != Some(t[1]))
        || spec
            .returns
            .iter()
            .any(|row| row.len() != k || row.iter().any(|v| !v.is_finite()))
        || spec
            .evaluation
            .as_ref()
            .is_some_and(|e| e.holdout == 0 || !(e.decay > 0. && e.decay < 1.))
        || horizon == 0
        || spec.forecast.simulations < 2
        || horizon > i32::MAX as usize
        || spec.periods[n - 1].checked_add(horizon as i32).is_none()
    {
        return Err(Error::Validation(
            "Invalid DCC labels, return panel, calendar, holdout or forecast settings".into(),
        ));
    }
    if horizon > 1 && spec.marginal.distribution == VolatilityDistribution::StudentT {
        return Err(Error::Validation(
            "Multi-step DCC simulation requires Gaussian margins".into(),
        ));
    }
    check_names(&spec.names, false)?;
    let paths = if horizon > 1 {
        spec.forecast.simulations
    } else {
        0
    };
    let square = k.saturating_mul(k);
    check_workspace(
        square
            .saturating_mul(
                horizon
                    .saturating_mul(4)
                    .saturating_add(16)
                    .saturating_add(n.saturating_mul(2)),
            )
            .saturating_add(k.saturating_mul(total).saturating_mul(10))
            .saturating_add(holdout.saturating_mul(10)),
    )?;
    let work = n
        .saturating_add(paths.saturating_mul(horizon))
        .saturating_mul(k)
        .saturating_add(holdout.saturating_mul(n))
        .saturating_mul(square);
    if work > MAX_DCC_WORK {
        return Err(Error::Validation("DCC work budget exceeded".into()));
    }
    let origin = spec.periods[n - 1];
    let margins: Vec<_> = (0..k)
        .map(|j| {
            let y: Vec<f64> = spec.returns[..n].iter().map(|row| row[j]).collect();
            garch(&y, &spec.marginal)
        })
        .collect::<Result<_>>()?;
    let z = DMatrix::from_fn(k, n, |i, j| margins[i].standardized_residuals[j]);
    let (eq, iterations) = Equation::estimate(&z, spec.constant, spec.corrected)?;
    let mut history = Vec::with_capacity(n);
    let (correlation_log_likelihood, q) = eq.filter_with(&z, |t, r| {
        let sd = DVector::from_fn(k, |i, _| margins[i].variance[t].sqrt());
        let covariance = r.component_mul(&(&sd * sd.transpose()));
        positive_definite(&covariance)?;
        history.push(DccForecast {
            period: spec.periods[t],
            correlation: r.as_slice().to_vec(),
            covariance: covariance.as_slice().to_vec(),
        });
        Ok(())
    })?;
    let state = State {
        q,
        h: DVector::from_fn(k, |i, _| margins[i].next_variance),
    };
    let forecasts = state.forecast(&eq, &margins, &spec.forecast, origin)?;
    let scores = match &spec.evaluation {
        Some(eval) => evaluate(spec, eval, &eq, &margins, state)?,
        None => vec![],
    };
    Ok(DccFit {
        names: spec.names.clone(),
        frequency: spec.frequency.clone(),
        origin,
        margins,
        alpha: eq.alpha,
        beta: eq.beta,
        persistence: eq.alpha + eq.beta,
        corrected: eq.corrected,
        history,
        target: eq.target.as_slice().to_vec(),
        correlation_log_likelihood,
        iterations,
        paths,
        forecasts,
        scores,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::finance::dcc_example;
    use crate::{GarchModel, volatility_forecast};

    fn observations() -> Vec<f64> {
        let case: serde_json::Value =
            serde_json::from_str(include_str!("../tests/golden/volatility.json")).unwrap();
        serde_json::from_value(case["cases"][0]["y"].clone()).unwrap()
    }

    fn close(actual: f64, reference: f64) {
        assert!(
            (actual - reference).abs() < 0.00001,
            "{actual} vs {reference}"
        );
    }

    /// The 200-day panel of `tests/reference/correlation.R`.
    fn reference_panel() -> DccSpec {
        let mut spec = dcc_example();
        let y = observations();
        spec.periods = (1..=200).collect();
        spec.returns = (0..200)
            .map(|i| {
                let weight = if i / 16 % 2 == 0 { 0.8 } else { -0.8 };
                vec![y[i], 0.40 * y[i + 200] + weight * y[i]]
            })
            .collect();
        spec.evaluation = None;
        spec
    }

    #[test]
    fn dcc_matches_r_simplex_and_bivariate_log_density() -> Result<()> {
        // Rscript --vanilla finstack-quant/econ/tests/reference/correlation.R
        let fit = dcc(&reference_panel())?;
        close(fit.alpha, 0.558617701114);
        close(fit.beta, 0.320393710869);
        close(fit.correlation_log_likelihood, 76.103266965476);
        assert_eq!(fit.forecasts.len(), 1);
        assert_eq!(fit.forecasts[0].covariance.len(), 4);
        for (actual, expected) in fit.forecasts[0].covariance.iter().zip([
            0.381747869768,
            0.123193632844,
            0.123193632844,
            0.337515192143,
        ]) {
            close(*actual, expected);
        }
        Ok(())
    }

    #[test]
    fn simulated_variances_are_as_precise_as_independent_paths() -> Result<()> {
        // The second-step variance of each margin is analytic in the
        // univariate forecast. Bands are 1.96 standard errors of 100,000
        // independent paths from tests/reference/correlation.R. More than 7 of
        // 40 correct intervals miss with probability 7.1e-4.
        let bands = [3.2594889674267e-4, 4.1085821028802e-5];
        let mut spec = reference_panel();
        spec.forecast.horizon = 2;
        spec.forecast.simulations = 100_000;
        let mut misses = [0; 2];
        for seed in 0..40 {
            spec.forecast.seed = seed;
            let fit = dcc(&spec)?;
            for (j, band) in bands.into_iter().enumerate() {
                let analytic = volatility_forecast(&fit.margins[j], &spec.forecast)?;
                assert_eq!(analytic.paths, 0);
                let error = fit.forecasts[1].covariance[3 * j] - analytic.variance[1];
                misses[j] += usize::from(error.abs() > band);
            }
        }
        assert!(
            misses.iter().all(|&m| m <= 7),
            "{misses:?} of 40 intervals miss"
        );
        Ok(())
    }

    #[test]
    fn conditional_volatility_requires_feasible_transfers_and_stable_path_prefixes() -> Result<()> {
        // Nearly no slack remains. Moving mass between the two coefficients
        // improves the objective even though neither can increase on its own.
        let weights = [0.49, 0.51 - 1e-14];
        assert!(!simplex_optimum(weights, 0., |[a, b]| Some(
            weights[0] - a + 0.5 * (weights[1] - b)
        )));
        let mut spec = dcc_example();
        spec.forecast.horizon = 2;
        let short = dcc(&spec)?;
        spec.forecast.horizon = 4;
        let long = dcc(&spec)?;
        assert_eq!(short.forecasts, long.forecasts[..2]);
        let mut daily = dcc_example();
        daily.marginal.model = GarchModel::GjrGarch;
        let fit = dcc(&daily)?;
        let matrix = &fit.forecasts[0].covariance;
        positive_definite(&DMatrix::from_row_slice(2, 2, matrix))?;
        Ok(())
    }

    #[test]
    fn gjr_matches_independent_r_recursion_and_symmetric_expectation() -> Result<()> {
        let mut spec = dcc_example();
        spec.marginal.model = GarchModel::GjrGarch;
        spec.forecast.horizon = 3;
        let y = observations();
        let fit = garch(&y, &spec.marginal)?;
        close(fit.alpha, 0.026967102341);
        close(fit.beta, 0.74819295918);
        close(fit.gamma.unwrap(), 0.160332374216);
        close(fit.omega, 0.074663489962);
        close(fit.log_likelihood, -396.40028998294);
        close(fit.next_variance, 0.851197503596);
        // R optim, fixed second-moment backcast and unit-variance
        // Student t innovations, integrating over the two shock signs.
        for (distribution, second) in [
            (VolatilityDistribution::Normal, 0.8027144730775702),
            (VolatilityDistribution::StudentT, 0.9541148021949131),
        ] {
            spec.marginal.distribution = distribution;
            let fit = garch(&y, &spec.marginal)?;
            let forecast = volatility_forecast(&fit, &spec.forecast)?;
            assert_eq!(forecast.paths, 0);
            close(forecast.variance[1], second);
        }
        Ok(())
    }

    #[test]
    fn holdout_is_strict_and_each_prediction_precedes_the_return() -> Result<()> {
        let mut spec = dcc_example();
        let original = dcc(&spec)?;
        assert_eq!(original.origin, 21);
        assert_eq!(original.forecasts[0].period, 22);
        assert!(original.scores[0].covariance_change.is_none());
        assert!(original.scores[1].covariance_change.is_some());
        assert_eq!(original.scores[0].historical, original.scores[0].ewma);
        assert_eq!(original.paths, 0);
        assert!(original.alpha >= 0. && original.beta >= 0. && original.alpha + original.beta < 1.);
        spec.returns[23][0] = -0.28;
        let changed = dcc(&spec)?;
        assert_eq!(original.forecasts, changed.forecasts);
        assert_eq!(original.scores[..2], changed.scores[..2]);
        assert_ne!(original.scores[2].model, changed.scores[2].model);
        assert_eq!(
            original.scores[2].covariance_change,
            changed.scores[2].covariance_change
        );
        assert!(!changed.scores[2].covered_95[0]);
        Ok(())
    }

    #[test]
    fn ccc_limit_and_joint_paths_are_reproducible() -> Result<()> {
        let mut spec = dcc_example();
        spec.constant = true;
        let one = dcc(&spec)?;
        assert_eq!((one.alpha, one.beta), (0., 0.));
        let r = &one.forecasts[0].correlation;
        // R local GARCH profiles on the first 21 returns. With shock
        // weight and intercept tending to zero, the two beta minima are
        // 0.9927456114 and 0.9991610098. Both have positive one-sided
        // shock and intercept gradients. Stocks has a second basin near
        // beta 0.242. These controls use the local fit, crossprod(z)/21
        // and cov2cor. The fit contract does not require a global optimum.
        assert_eq!(one.target.len(), 4);
        for (&actual, expected) in one.target.iter().zip([
            1.0695826452439303,
            -0.03371837783182002,
            -0.03371837783182002,
            1.0083475459551605,
        ]) {
            close(actual, expected);
        }
        assert_eq!(r.len(), 4);
        close(r[1], -0.03246791319787772);
        assert_eq!(r[1], r[2]);
        spec.forecast.horizon = 4;
        let many = dcc(&spec)?;
        assert_eq!(many.forecasts[0], one.forecasts[0]);
        assert_eq!(many.paths, spec.forecast.simulations);
        assert_eq!(many, dcc(&spec)?);
        for step in many.forecasts {
            positive_definite(&DMatrix::from_row_slice(2, 2, &step.covariance))?;
        }
        Ok(())
    }

    #[test]
    fn singular_panels_timing_and_excessive_budgets_fail() {
        let mut spec = dcc_example();
        spec.periods[12] += 1;
        assert!(dcc(&spec).is_err());
        let mut spec = dcc_example();
        spec.forecast.horizon = usize::MAX;
        assert!(dcc(&spec).is_err());
        let mut spec = dcc_example();
        for row in &mut spec.returns {
            row[1] = row[0];
        }
        assert!(dcc(&spec).is_err());
        let mut spec = dcc_example();
        spec.forecast.horizon = 3;
        spec.marginal.distribution = VolatilityDistribution::StudentT;
        assert!(dcc(&spec).is_err());
    }

    #[test]
    fn normalize_handles_extreme_scales_and_strict_score_rejects_singular_psd() {
        let q_huge = DMatrix::from_row_slice(2, 2, &[1.0e200, 0.5e200, 0.5e200, 1.0e200]);
        let r_huge = to_correlation(&q_huge).expect("huge scale diagonal normalization succeeds");
        assert!((r_huge[(0, 1)] - 0.5).abs() < 1e-14);

        let q_tiny = DMatrix::from_row_slice(2, 2, &[1.0e-200, -0.5e-200, -0.5e-200, 1.0e-200]);
        let r_tiny = to_correlation(&q_tiny).expect("tiny scale diagonal normalization succeeds");
        assert!((r_tiny[(0, 1)] + 0.5).abs() < 1e-14);

        let q_mixed = DMatrix::from_row_slice(2, 2, &[1.0e200, 0.5, 0.5, 1.0e-200]);
        let r_mixed =
            to_correlation(&q_mixed).expect("mixed scale diagonal normalization succeeds");
        assert!((r_mixed[(0, 1)] - 0.5).abs() < 1e-14);

        // Rank-1 singular PSD covariance passes PSD validation but must fail strict scoring.
        let singular_psd = DMatrix::from_row_slice(2, 2, &[1.0, 1.0, 1.0, 1.0]);
        let err = DVector::from_vec(vec![0.1, -0.1]);
        assert!(score(&singular_psd, &err).is_err());
    }

    #[test]
    fn loss_compensates_cancelling_log_determinant_terms() -> Result<()> {
        // 2^512 and 2^-512 are exact IEEE 754 reciprocals, so
        // 0.5 * (log(2^512) + log(4) + log(2^-512)) == ln(2) exactly.
        let hi = 1.340_780_792_994_259_7e154_f64;
        let lo = 1.0 / hi;
        let matrix = DMatrix::from_diagonal(&DVector::from_vec(vec![hi, 4.0, lo]));
        let z = DVector::zeros(3);
        let value = loss(&matrix, &z)?;
        assert!((value - std::f64::consts::LN_2).abs() <= 4.0 * f64::EPSILON);
        Ok(())
    }
}
