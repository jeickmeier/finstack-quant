//! Observation-level nonlinear GMM and simulated method of moments.
//!
//! See Hansen (1982), Hansen, Heaton & Yaron (1996), Andrews & Lu (2001)
//! and Duffie & Singleton (1993). For linear IV designs see [`crate::gmm`].
//!
//! Each trial parameter vector produces a matrix of contributions. The criterion uses
//! the mean discrepancy, while uncertainty retains variation across rows. Keep the same
//! column definitions throughout optimization and numerical differentiation.

use crate::{
    HacKernel, check_finite, check_names, check_work, check_workspace, ensure_finite_computation,
    map_core_numeric, optimize, series::correlogram::long_run,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cbrt, exp, log},
        linalg::{rows_of, symmetric_eigen, whitened_derivative_solve},
        random::Pcg64Rng,
        solver_multi::{LevenbergMarquardtSolver, LmSolution, LmTerminationReason},
        special_functions::chi_squared_survival,
        stats::mean,
        summation::neumaier_sum,
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Weight applied to the mean discrepancy vector.
///
/// The identity and supplied choices fix the weight independently of the sample. The
/// remaining choices estimate the inverse long-run covariance and can support the
/// overidentification test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MomentWeighting {
    /// Unit weight in original moment units.
    Identity,
    /// A fixed positive definite matrix supplied by the caller.
    Supplied,
    /// Invert the moment covariance evaluated at the caller's consistent pilot.
    Optimal,
    /// Estimate with identity, then invert moment covariance at that solution.
    TwoStep,
    /// Reestimate covariance and minimize until optimizer coordinates stabilize
    /// within 1e-8 times one plus their magnitude, allowing at most 64 stages.
    Iterated,
    /// Invert moment covariance at every objective evaluation.
    Cue,
}

/// Open interval for one parameter, in model units.
///
/// Use finite endpoints where specified and place the initial value strictly inside the
/// interval. Omit both endpoints to leave this parameter unconstrained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParameterBound {
    /// Strict lower limit, omitted for no lower limit.
    pub lower: Option<f64>,
    /// Strict upper limit, omitted for no upper limit.
    pub upper: Option<f64>,
}

/// Observed contributions and estimation controls for smooth moment models.
///
/// For `p` parameters, `q` moments and `n` observations, use 1 to 32 parameters, `p` to
/// 128 moments and more than `p` observations. Each row in `observed` has `q` entries.
/// Apply the same units and ordering in the callback.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MomentSpec {
    /// Unique parameter names in callback order.
    pub parameters: Vec<String>,
    /// Unique discrepancy labels in column order.
    pub moments: Vec<String>,
    /// One finite starting coefficient per parameter in model units, strictly inside its
    /// bounds. Optimal weighting uses this vector as the consistent pilot.
    pub initial: Vec<f64>,
    /// One open interval per parameter, omitted for an unconstrained fit.
    pub bounds: Option<Vec<ParameterBound>>,
    /// An `n` by `q` matrix of finite contributions in `moments` order, one row per
    /// consecutive period, oldest first. Limit the matrix to one million entries.
    pub observed: Vec<Vec<f64>>,
    /// Criterion weight policy. Optimal requires a consistent initial estimate.
    pub weighting: MomentWeighting,
    /// Symmetric positive definite `q` by `q` matrix in moment order. Supply only for
    /// `MomentWeighting::Supplied`, which requires it.
    pub weight: Option<Vec<Vec<f64>>>,
    /// Center scores for covariance estimation. Defaults to false. SMM always centers.
    #[serde(default)]
    pub center: bool,
    /// Number of positive Bartlett lags, strictly below `n`. Zero uses only
    /// contemporaneous products.
    #[serde(default)]
    pub bandwidth: usize,
}

/// A single simulation path reused across the entire optimization and inference.
///
/// Choose exactly one innovation source. The simulator sees the full path each time. The
/// estimator discards the leading burn-in rows before computing simulated means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmmSpec {
    /// Observations, transforms and either identity or two-step weighting.
    pub model: MomentSpec,
    /// Positive number of simulated periods retained after burn-in.
    pub simulation_length: usize,
    /// Number of additional leading periods passed to the simulator and discarded before
    /// averaging. Use zero to retain the whole path.
    pub burn_in: usize,
    /// PCG64 stream-zero seed for standard normal innovations. Required when
    /// `innovations` is absent and omitted for an explicit path.
    pub seed: Option<u32>,
    /// Fixed finite path in chronological order with `burn_in + simulation_length`
    /// values. Omit when `seed` supplies the path.
    pub innovations: Option<Vec<f64>>,
}

/// Numerical diagnostics for one criterion weight, including each CUE evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeightUpdate {
    /// Number of resolved positive eigenvalues.
    pub rank: usize,
    /// Spectral condition number of the weight.
    pub condition: f64,
}

/// Efficient overidentification test and Andrews–Lu model and moment selection criteria.
///
/// # References
///
/// * Andrews and Lu (2001), [Consistent Model and Moment Selection Procedures for GMM
///   Estimation with Application to Dynamic Panel Data
///   Models](https://doi.org/10.1016/S0304-4076(00)00077-4). The reported criteria use the
///   number of excess moment conditions and a coefficient of 2.01 for HQIC.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MomentTest {
    /// Sample size times the minimized efficient criterion.
    pub hansen_j: f64,
    /// Number of moments minus number of parameters.
    pub df: usize,
    /// Upper chi-square probability under the joint moment restrictions.
    pub p_value: f64,
    /// J minus twice the excess moment count. Smaller is preferred.
    pub mmsc_aic: f64,
    /// J minus log(n) times the excess moment count.
    pub mmsc_bic: f64,
    /// J minus 2.01 log(log(n)) times the excess moment count.
    pub mmsc_hqic: f64,
}

/// Fitted structural coefficients, criterion and uncertainty on the original scale.
///
/// Structural parameters follow `parameters`, including both coefficient covariance
/// axes. The criterion weight and moment covariance use `moments` on both axes.
/// Simulation fields distinguish observed and retained path lengths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MomentFit {
    /// Number of observed periods.
    pub nobs: usize,
    /// Parameter labels shared by both coefficient vectors and both axes of the
    /// coefficient covariance.
    pub parameters: Vec<String>,
    /// Discrepancy labels in callback column order, also indexing the rows of
    /// `jacobian`.
    pub moments: Vec<String>,
    /// Fitted structural values in model units, one per entry in `parameters`.
    pub coefficients: Vec<f64>,
    /// Final optimizer coordinates in parameter order, before applying the bound
    /// transforms.
    pub unconstrained: Vec<f64>,
    /// Diagonal of the derivative of coefficients with respect to optimizer coordinates.
    pub transform_jacobian: Vec<f64>,
    /// One observed mean minus model-implied mean per moment, in that moment’s original
    /// units.
    pub means: Vec<f64>,
    /// Derivatives of mean discrepancies by structural coefficient, moments by parameters.
    pub jacobian: Vec<Vec<f64>>,
    /// Sandwich covariance of the estimated coefficients, including simulation noise.
    pub covariance: Vec<Vec<f64>>,
    /// Square roots of the diagonal of the coefficient covariance.
    pub std_errors: Vec<f64>,
    /// Final long-run covariance of root-n mean discrepancies.
    pub moment_covariance: Vec<Vec<f64>>,
    /// Policy used to estimate the criterion weight.
    pub weighting: MomentWeighting,
    /// Final criterion weight matrix, square with both axes in `moments` order.
    pub weight: Vec<Vec<f64>>,
    /// Weight diagnostics in computation order, including the final weight.
    pub updates: Vec<WeightUpdate>,
    /// Final weighted squared norm of the mean discrepancies, without a sample-size factor.
    pub objective: f64,
    /// Total optimizer iterations across fixed-weight stages.
    pub iterations: usize,
    /// Hansen J and moment selection criteria for more moments than parameters with
    /// estimated efficient weights. Absent for exactly identified fits and fixed
    /// identity or supplied weights.
    pub test: Option<MomentTest>,
    /// Retained simulated periods, absent for GMM.
    pub simulation_length: Option<usize>,
    /// Retained simulation length divided by observed sample size, absent for GMM.
    pub simulation_ratio: Option<f64>,
    /// Variance inflation of one plus inverse length ratio, or one for GMM.
    pub simulation_multiplier: f64,
}

fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}

fn rows(data: &[Vec<f64>], n: usize, q: usize) -> Result<()> {
    if data.len() != n || data.iter().any(|r| r.len() != q) {
        return Err(invalid(
            "moment contributions have the wrong row or column count",
        ));
    }
    check_finite(data.iter().flatten())
}

fn sample_mean(values: &[f64]) -> Result<f64> {
    mean(values)
        .map_err(|e| map_core_numeric("moment mean", e))?
        .ok_or_else(|| invalid("empty moment column"))
}

fn average(values: impl Iterator<Item = f64>, n: usize) -> Result<f64> {
    neumaier_sum(values.map(|v| v / n as f64)).map_err(|e| map_core_numeric("moment average", e))
}

impl ParameterBound {
    fn contains(self, x: f64) -> bool {
        x.is_finite()
            && self.lower.is_none_or(|v| v.is_finite() && x > v)
            && self.upper.is_none_or(|v| v.is_finite() && x < v)
    }
    pub(crate) fn encode(self, x: f64) -> Result<f64> {
        if !self.contains(x) {
            return Err(invalid(
                "initial coefficients must be finite and strictly inside finite bounds",
            ));
        }
        let z = match (self.lower, self.upper) {
            (None, None) => x,
            (Some(l), None) => log(x - l),
            (None, Some(u)) => log(u - x),
            (Some(l), Some(u)) => log(x - l) - log(u - x),
        };
        ensure_finite_computation(z, "parameter transform overflow")
    }
    pub(crate) fn decode(self, z: f64) -> Result<(f64, f64)> {
        let (value, slope) = match (self.lower, self.upper) {
            (None, None) => (z, 1.),
            (Some(l), None) => (l + exp(z), exp(z)),
            (None, Some(u)) => (u - exp(z), -exp(z)),
            (Some(l), Some(u)) => {
                let e = exp(-z.abs());
                let tail = e / (1. + e);
                let distance = (u - l) * tail;
                (
                    if z < 0. { l + distance } else { u - distance },
                    distance / (1. + e),
                )
            }
        };
        if !self.contains(value) || !slope.is_finite() || slope == 0. {
            return Err(Error::Computation(
                "parameter transform reached a numerical boundary".into(),
            ));
        }
        Ok((value, slope))
    }
}

struct Weight {
    map: DMatrix<f64>,
    info: WeightUpdate,
}

impl Weight {
    fn new(matrix: &[Vec<f64>], inverse: bool) -> Result<Self> {
        let q = matrix.len();
        let flat: Vec<_> = matrix.iter().flatten().copied().collect();
        let (values, vectors) = symmetric_eigen(&flat, q, f64::EPSILON, 1000)
            .map_err(|e| Error::Validation(format!("invalid moment weight: {e}")))?;
        let largest = values.iter().copied().fold(0., f64::max);
        let smallest = values.iter().copied().fold(f64::INFINITY, f64::min);
        let rank = values
            .iter()
            .filter(|&&x| x > largest * (8. * q as f64 * f64::EPSILON))
            .count();
        if rank != q {
            return Err(Error::Validation(format!(
                "moment weight must be positive definite, numerical rank {rank} of {q}"
            )));
        }
        let map = DMatrix::from_fn(q, q, |i, j| {
            let scale = values[i].sqrt();
            let loading = vectors[j * q + i];
            if inverse {
                loading / scale
            } else {
                loading * scale
            }
        });
        // The symmetric square root is continuous across eigenvector sign
        // changes and swaps. CUE differentiates the weighted residual itself.
        let map = DMatrix::from_row_slice(q, q, &vectors) * map;
        Ok(Self {
            map,
            info: WeightUpdate {
                rank,
                condition: largest / smallest,
            },
        })
    }

    fn criterion(&self, means: &DVector<f64>) -> Result<f64> {
        ensure_finite_computation(
            (&self.map * means).norm_squared(),
            "moment objective overflow",
        )
    }
}

/// GMM stores observed minus implied values in each column. SMM stores the
/// original observed columns, because the simulated mean shifts every observed
/// row by the same amount and disappears under centering. Both retain the full
/// discrepancy in `means` for evaluating the objective.
struct Contributions {
    means: DVector<f64>,
    columns: Vec<Vec<f64>>,
}

impl Contributions {
    fn covariance(&self, spec: &MomentSpec, multiplier: f64) -> Result<Vec<Vec<f64>>> {
        let periods: Vec<_> = (0..spec.observed.len() as i64).collect();
        let columns: Vec<_> = self.columns.iter().map(Vec::as_slice).collect();
        let mut cov = long_run(
            &periods,
            &columns,
            spec.bandwidth,
            HacKernel::Bartlett,
            spec.center || multiplier > 1.,
        )?;
        for v in cov.iter_mut().flatten() {
            *v = ensure_finite_computation(*v * multiplier, "moment covariance overflow")?;
        }
        Ok(cov)
    }
}

fn validate(spec: &MomentSpec, batch: usize) -> Result<Vec<ParameterBound>> {
    let p = spec.parameters.len();
    let q = spec.moments.len();
    let n = spec.observed.len();
    if !(1..=optimize::MAX_PARAMETERS).contains(&p)
        || q < p
        || q > 128
        || n <= p
        || spec.initial.len() != p
        || spec.bandwidth >= n
    {
        return Err(invalid(
            "require 1..32 parameters, p..128 moments, n > p, one start per parameter and bandwidth < n",
        ));
    }
    if batch.max(n).saturating_mul(q) > 1_000_000 {
        return Err(invalid("moment batch exceeds one million entries"));
    }
    check_workspace(batch.max(n) * q * 10 + q * q * 12)?;
    check_work(
        (n * q * q).saturating_mul(spec.bandwidth + 1),
        "moment covariance",
    )?;
    check_names(&spec.parameters, false)?;
    check_names(&spec.moments, false)?;
    rows(&spec.observed, n, q)?;
    match (&spec.weight, spec.weighting) {
        (Some(w), MomentWeighting::Supplied) => rows(w, q, q)?,
        (None, MomentWeighting::Supplied) | (Some(_), _) => {
            return Err(invalid("provide weight exactly for supplied weighting"));
        }
        _ => (),
    }
    match &spec.bounds {
        Some(b) if b.len() != p => Err(invalid("one interval per parameter is required")),
        Some(b) => Ok(b.clone()),
        None => Ok(vec![ParameterBound::default(); p]),
    }
}

/// Fit smooth observation-level generalized moments, minimizing g' W g for mean discrepancy g.
///
/// # Arguments
///
/// * `spec` - Use [`crate::MomentSpec`] with `p` named parameters and `q` named moments,
///   where `1 ≤ p ≤ 32` and `p ≤ q ≤ 128`. Supply `n` chronological rows of `q` observed
///   contributions with `n > p` and a Bartlett bandwidth below `n`. Give one initial value
///   per parameter strictly inside any bounds. Provide a weight matrix exactly when choosing
///   `MomentWeighting::Supplied`.
/// * `model` - Deterministic callback receiving the current parameter vector in
///   `spec.parameters` order and model units. Return one finite implied row per observation,
///   in observed column order. The estimator subtracts these rows from `spec.observed`. For
///   signed moments, use an `n` by `q` observed matrix filled with zeros and return the
///   negative of each desired contribution. Each batch may contain at most one million
///   cells.
///
/// # Returns
///
/// A [`crate::MomentFit`] with structural coefficients, the unscaled minimized
/// objective, a moment-by-parameter derivative and sandwich uncertainty. The
/// overidentification test requires excess moments and an estimated efficient weight.
///
/// # Errors
///
/// Rejects invalid designs, callback failures, singular weights or derivatives and failed convergence.
///
/// # References
///
/// * Hansen (1982), [Large Sample Properties of Generalized Method of Moments
///   Estimators](https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf).
///   Moment conditions, inference and the J statistic.
/// * Hansen, Heaton and Yaron (1996), [Finite-Sample Properties of Some Alternative GMM
///   Estimators](https://doi.org/10.1080/07350015.1996.10524656). Two-step, iterated and
///   continuously updated criteria.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{MomentSpec, MomentWeighting, nonlinear_gmm};
///
/// let spec = MomentSpec {
///     parameters: vec!["location".into()], moments: vec!["mean".into()],
///     initial: vec![0.], bounds: None, observed: vec![vec![1.], vec![2.], vec![3.]],
///     weighting: MomentWeighting::Identity, weight: None, center: true, bandwidth: 0,
/// };
/// let fit = nonlinear_gmm(&spec, |theta| Ok(vec![vec![theta[0]]; 3]))?;
/// assert_eq!(fit.parameters, ["location"]);
/// assert!(fit.test.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn nonlinear_gmm(
    spec: &MomentSpec,
    model: impl FnMut(&[f64]) -> Result<Vec<Vec<f64>>>,
) -> Result<MomentFit> {
    fit(spec, None, model)
}

/// Fit simulated moments with a fixed common path and the 1 + n / L noise adjustment.
///
/// # Arguments
///
/// * `spec` - Use [`crate::SmmSpec`] with observed rows and parameter controls in
///   [`crate::MomentSpec`]. Choose identity or two-step weighting, a positive retained
///   length and a burn-in count. Provide either a seed for standard normal draws or a
///   complete fixed path. Covariance is always centered and assumes independent observed and
///   simulated histories of the same stationary process.
/// * `simulator` - Callback receiving the current structural coefficients in parameter order
///   and the same chronological innovations at every evaluation. Return one finite row per
///   innovation, including burn-in, with columns in observed moment order and units. The
///   estimator discards the leading burn-in rows. Each observed or simulated batch is
///   limited to one million cells.
///
/// # Returns
///
/// A [`crate::MomentFit`] with the retained path length, simulation-to-observation ratio
/// and variance multiplier. The coefficient covariance already includes the simulation
/// adjustment. An overidentified two-step fit also reports the J test.
///
/// # Errors
///
/// Rejects unsupported weighting, inconsistent innovations, invalid batches and failed inference.
///
/// # References
///
/// * Duffie and Singleton (1993), [Simulated Moments Estimation of Markov Models of Asset
///   Prices](https://doi.org/10.2307/2951768). The simulation adjustment here assumes
///   independent observed and simulated histories from the same stationary process.
pub fn smm(
    spec: &SmmSpec,
    mut simulator: impl FnMut(&[f64], &[f64]) -> Result<Vec<Vec<f64>>>,
) -> Result<MomentFit> {
    if !matches!(
        spec.model.weighting,
        MomentWeighting::Identity | MomentWeighting::TwoStep
    ) || spec.simulation_length == 0
    {
        return Err(invalid(
            "SMM requires identity or two-step weighting and positive simulation length",
        ));
    }
    let total = spec.simulation_length.saturating_add(spec.burn_in);
    if total > 1_000_000 {
        return Err(invalid("simulation path exceeds one million periods"));
    }
    let draws = match (&spec.innovations, spec.seed) {
        (Some(values), None) if values.len() == total => {
            check_finite(values)?;
            values.clone()
        }
        (None, Some(seed)) => {
            let mut rng = Pcg64Rng::new(u64::from(seed), 0);
            (0..total)
                .map(|_| rng.normal(0., 1.))
                .collect::<Result<Vec<_>>>()?
        }
        _ => {
            return Err(invalid(
                "provide either a seed or one innovation per period including burn-in",
            ));
        }
    };
    fit(&spec.model, Some(spec), |theta| simulator(theta, &draws))
}

fn decode(bounds: &[ParameterBound], z: &[f64]) -> Result<(Vec<f64>, Vec<f64>)> {
    bounds.iter().zip(z).map(|(&b, &v)| b.decode(v)).collect()
}

fn contributions(
    spec: &MomentSpec,
    simulation: Option<&SmmSpec>,
    predicted: Vec<Vec<f64>>,
) -> Result<Contributions> {
    let n = spec.observed.len();
    let q = spec.moments.len();
    let expected_rows = simulation.map_or(n, |s| s.simulation_length + s.burn_in);
    rows(&predicted, expected_rows, q)?;
    let mut means = DVector::zeros(q);
    let mut columns = Vec::with_capacity(q);
    for j in 0..q {
        let mut col: Vec<_> = spec.observed.iter().map(|row| row[j]).collect();
        if let Some(sim) = simulation {
            // The simulated mean is a constant offset in every row. Center the
            // original series for HAC to avoid losing variation to that shift.
            let simulated: Vec<_> = predicted[sim.burn_in..].iter().map(|r| r[j]).collect();
            means[j] = ensure_finite_computation(
                sample_mean(&col)? - sample_mean(&simulated)?,
                "SMM discrepancy overflow",
            )?;
        } else {
            for (value, model) in col.iter_mut().zip(&predicted) {
                *value = ensure_finite_computation(*value - model[j], "GMM discrepancy overflow")?;
            }
            means[j] = sample_mean(&col)?;
        }
        columns.push(col);
    }
    Ok(Contributions { means, columns })
}

// Differentiate the vector of weighted mean contributions directly. A scalar
// objective can lose the entire descent increment to rounding at a nonzero
// minimum. Overidentified models must instead satisfy first-order stationarity.
fn minimize(
    start: &[f64],
    q: usize,
    mut residual: impl FnMut(&[f64]) -> Result<DVector<f64>>,
) -> Result<LmSolution> {
    let solver = LevenbergMarquardtSolver::new(f64::MIN_POSITIVE, 1e-12, 300)?;
    let solution = solver.solve_least_squares(
        |z, out| {
            out.copy_from_slice(residual(z)?.as_slice());
            Ok(())
        },
        start,
        q,
    )?;
    if !matches!(
        solution.stats.termination_reason,
        LmTerminationReason::StepTooSmall | LmTerminationReason::ConvergedResidualNorm
    ) {
        return Err(Error::Computation(format!(
            "moment solver stopped at {:?}",
            solution.stats.termination_reason
        )));
    }
    let r = residual(&solution.params)?;
    let mut probe = solution.params.clone();
    for (j, &z) in solution.params.iter().enumerate() {
        let unit = z.abs().max(1.);
        let h = cbrt(f64::EPSILON) * unit;
        probe[j] = z + h;
        let upper = residual(&probe)?;
        probe[j] = z - h;
        let lower = residual(&probe)?;
        probe[j] = z;
        let slope = (upper - lower) / (2. * h);
        let scale = slope.norm();
        if scale > 0. {
            let projection = (&slope / scale).dot(&r);
            if !projection.is_finite() || projection.abs() > 1e-8 * r.norm().max(scale * unit) {
                return Err(Error::Computation(
                    "moment fit failed the first-order stationarity check".into(),
                ));
            }
        }
    }
    Ok(solution)
}

fn fit(
    spec: &MomentSpec,
    simulation: Option<&SmmSpec>,
    mut model: impl FnMut(&[f64]) -> Result<Vec<Vec<f64>>>,
) -> Result<MomentFit> {
    let n = spec.observed.len();
    let q = spec.moments.len();
    let p = spec.parameters.len();
    let batch = simulation.map_or(n, |s| s.burn_in + s.simulation_length);
    let bounds = validate(spec, batch)?;
    let start = bounds
        .iter()
        .zip(&spec.initial)
        .map(|(&b, &v)| b.encode(v))
        .collect::<Result<Vec<_>>>()?;
    let simulation_length = simulation.map(|s| s.simulation_length);
    let multiplier = simulation_length.map_or(1., |l| 1. + n as f64 / l as f64);
    let work_per_call = batch.max(n) * q;
    let mut work = 0usize;
    let mut evaluate = |theta: &[f64]| {
        work = work.saturating_add(work_per_call);
        check_work(work, "moment callback evaluation")?;
        contributions(spec, simulation, model(theta)?)
    };
    // In CUE each trial point also rebuilds the lag sums and weight. Enforce
    // the work limit across all updates, including rejected line-search steps.
    let covariance_work = (n * q * q)
        .saturating_mul(spec.bandwidth + 1)
        .saturating_add(q * q * q);
    let mut spent = 0usize;
    let mut covariance_at = |data: &Contributions| {
        spent = spent.saturating_add(covariance_work);
        check_work(spent, "moment covariance updates")?;
        data.covariance(spec, multiplier)
    };
    let mut updates = Vec::new();
    let mut iterations = 0;
    let mut point = start;
    let mut stage = 0;
    let cue = spec.weighting == MomentWeighting::Cue;
    let (weight, final_rows) = loop {
        let fixed = match spec.weighting {
            MomentWeighting::Supplied => Weight::new(
                spec.weight
                    .as_deref()
                    .ok_or_else(|| invalid("missing weight"))?,
                false,
            )?,
            MomentWeighting::Optimal | MomentWeighting::Iterated | MomentWeighting::TwoStep
                if stage > 0 || spec.weighting == MomentWeighting::Optimal =>
            {
                let pilot = evaluate(&decode(&bounds, &point)?.0)?;
                Weight::new(&covariance_at(&pilot)?, true)?
            }
            _ => Weight {
                map: DMatrix::identity(q, q),
                info: WeightUpdate {
                    rank: q,
                    condition: 1.,
                },
            },
        };
        if !cue {
            updates.push(fixed.info.clone());
        }
        let optimum = minimize(&point, q, |z| {
            let (theta, _) = decode(&bounds, z)?;
            let data = evaluate(&theta)?;
            if cue {
                let w = Weight::new(&covariance_at(&data)?, true)?;
                updates.push(w.info);
                Ok(w.map * data.means)
            } else {
                Ok(&fixed.map * data.means)
            }
        })?;
        iterations += optimum.stats.iterations;
        let stable = point
            .iter()
            .zip(&optimum.params)
            .all(|(a, b)| (a - b).abs() <= 1e-8 * (1. + a.abs()));
        point = optimum.params;
        stage += 1;
        let repeat = match spec.weighting {
            MomentWeighting::TwoStep => stage < 2,
            MomentWeighting::Iterated => stage < 2 || !stable,
            _ => false,
        };
        if !repeat {
            let data = evaluate(&decode(&bounds, &point)?.0)?;
            let final_weight = if cue {
                let w = Weight::new(&covariance_at(&data)?, true)?;
                updates.push(w.info.clone());
                w
            } else {
                fixed
            };
            break (final_weight, data);
        }
        if stage >= 64 {
            return Err(Error::Computation(
                "iterated GMM failed to converge after 64 updates".into(),
            ));
        }
    };
    let (coefficients, transform_jacobian) = decode(&bounds, &point)?;
    let mut jacobian = DMatrix::zeros(q, p);
    for j in 0..p {
        let h = cbrt(f64::EPSILON) * point[j].abs().max(1.);
        let mut probe = coefficients.clone();
        let high = bounds[j].decode(point[j] + h)?.0;
        let low = bounds[j].decode(point[j] - h)?.0;
        probe[j] = high;
        let upper = evaluate(&probe)?.means;
        probe[j] = low;
        let lower = evaluate(&probe)?.means;
        jacobian.set_column(j, &((upper - lower) / (high - low)));
    }
    check_finite(jacobian.iter())?;
    let derivative = whitened_derivative_solve(
        &weight.map * &jacobian,
        &weight.map,
        8.,
        n,
        weight.map.amax(),
    )?;
    let moment_covariance = covariance_at(&final_rows)?;
    let meat = DMatrix::from_fn(q, q, |i, j| moment_covariance[i][j]);
    let covariance = &derivative * meat * derivative.transpose() / n as f64;
    let std_errors: Vec<_> = covariance.diagonal().iter().map(|v| v.sqrt()).collect();
    let objective = weight.criterion(&final_rows.means)?;
    let matrix = weight.map.transpose() * weight.map;
    check_finite(covariance.iter().chain(&std_errors).chain(matrix.iter()))?;
    let test = if q > p
        && !matches!(
            spec.weighting,
            MomentWeighting::Identity | MomentWeighting::Supplied
        ) {
        let df = q - p;
        let hansen_j = ensure_finite_computation(n as f64 * objective, "Hansen J overflow")?;
        let ln_n = log(n as f64);
        Some(MomentTest {
            hansen_j,
            df,
            p_value: chi_squared_survival(hansen_j, df)?,
            mmsc_aic: hansen_j - 2. * df as f64,
            mmsc_bic: hansen_j - ln_n * df as f64,
            mmsc_hqic: hansen_j - 2.01 * log(ln_n) * df as f64,
        })
    } else {
        None
    };
    Ok(MomentFit {
        nobs: n,
        parameters: spec.parameters.clone(),
        moments: spec.moments.clone(),
        coefficients,
        unconstrained: point,
        transform_jacobian,
        means: final_rows.means.as_slice().to_vec(),
        jacobian: rows_of(&jacobian),
        covariance: rows_of(&covariance),
        std_errors,
        moment_covariance,
        weighting: spec.weighting,
        weight: rows_of(&matrix),
        updates,
        objective,
        iterations,
        test,
        simulation_length,
        simulation_ratio: simulation_length.map(|l| l as f64 / n as f64),
        simulation_multiplier: multiplier,
    })
}

/// Lag moments for a complete, evenly spaced series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AutocovarianceSpec {
    /// At least two finite observations on a consecutive, equally spaced grid, oldest
    /// first.
    pub values: Vec<f64>,
    /// Largest lag included, from zero to sample size minus one.
    pub max_lag: usize,
    /// Divide by the lag-zero covariance to estimate autocorrelations.
    pub standardized: bool,
}

/// Lag estimates and contributions to their sampling uncertainty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AutocovarianceFit {
    /// Full sample mean in the original units.
    pub mean: f64,
    /// One estimate per lag starting at zero, in squared observation units or
    /// dimensionless when standardized.
    pub values: Vec<f64>,
    /// Centered influence terms by observation and lag, before division by n.
    pub influence: Vec<Vec<f64>>,
}

/// Estimate demeaned lag products using the full sample divisor at every lag.
///
/// Missing leading products contribute zero. Influence rows include the derivative
/// through the sample mean and, for autocorrelations, through lag-zero variance.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::AutocovarianceSpec`] with at least two finite, equally spaced
///   observations in chronological order. Choose an inclusive maximum lag from zero through
///   sample size minus one. Set `standardized` for autocorrelations, which require positive
///   variance. Otherwise the outputs use squared observation units.
///
/// # Returns
///
/// An [`crate::AutocovarianceFit`] with the full-sample mean, one value per lag from
/// zero through `max_lag` and an observation-by-lag influence matrix. Standardization
/// returns autocorrelations and adjusts the influence rows accordingly.
///
/// # Errors
///
/// Rejects invalid lag orders, nonfinite values, excessive output or zero variance
/// when standardization is requested.
///
/// # References
///
/// * Brockwell and Davis (2016), [Introduction to Time Series and Forecasting, 3rd
///   ed.](https://doi.org/10.1007/978-3-319-29854-2). Every sample lag product uses the full
///   observation count as its divisor.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AutocovarianceSpec, autocovariances};
///
/// let fit = autocovariances(&AutocovarianceSpec {
///     values: vec![1., 2., 3., 2.], max_lag: 1, standardized: true,
/// })?;
/// assert_eq!(fit.values, [1., 0.]);
/// assert_eq!(fit.influence.len(), 4);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn autocovariances(spec: &AutocovarianceSpec) -> Result<AutocovarianceFit> {
    let n = spec.values.len();
    if n < 2 || spec.max_lag >= n {
        return Err(invalid("require two or more periods and max_lag < n"));
    }
    check_workspace(n.saturating_mul(spec.max_lag + 6))?;
    check_finite(&spec.values)?;
    let mean = sample_mean(&spec.values)?;
    let mut x: Vec<_> = spec.values.iter().map(|v| v - mean).collect();
    if spec.standardized {
        let scale = crate::max_abs(&x);
        if scale == 0. {
            return Err(invalid("standardization requires positive variance"));
        }
        for value in &mut x {
            *value /= scale;
        }
    }
    let mut values = Vec::with_capacity(spec.max_lag + 1);
    let mut influence = vec![vec![0.; spec.max_lag + 1]; n];
    for h in 0..=spec.max_lag {
        let pairs = x[h..].iter().zip(&x);
        let gamma = average(pairs.clone().map(|(a, b)| a * b), n)?;
        let sensitivity = average(pairs.map(|(a, b)| a + b), n)?;
        values.push(gamma);
        for (t, row) in influence.iter_mut().enumerate() {
            let product = if t < h { 0. } else { x[t] * x[t - h] };
            row[h] = product - gamma - sensitivity * x[t];
        }
    }
    if spec.standardized {
        let variance = values[0];
        if variance <= 0. {
            return Err(invalid("standardization requires positive variance"));
        }
        for (lag, value) in values.iter_mut().enumerate().rev() {
            *value /= variance;
            for row in &mut influence {
                row[lag] = (row[lag] - *value * row[0]) / variance;
            }
        }
    }
    check_finite(values.iter().chain(influence.iter().flatten()))?;
    Ok(AutocovarianceFit {
        mean,
        values,
        influence,
    })
}
