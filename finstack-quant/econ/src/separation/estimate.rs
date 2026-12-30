//! Deterministic multi-start estimation for non-Gaussian systems.
//!
//! Reuse the same centered and whitened sample for every start. A start
//! that cannot supply the requested covariance is excluded even when the
//! objective itself is finite.
use super::{
    common::{Matrix, Sample, failure, invalid, rotate, validate},
    dependence::{self, Measure},
    diagonal::{self, Rotation},
    parametric,
};
use crate::{MomentFit, MomentWeighting, check_finite, check_work};
use finstack_quant_core::{
    Result,
    math::{linalg::rows_of, random::Pcg64Rng},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Sampling covariance for the likelihood parameters in optimizer coordinates.
///
/// Applies to fitted linear forms and any free marginal shape coordinates
/// in [`crate::SeparationFit`]. Moment estimators report their own covariance
/// inside the GMM result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeparationCovariance {
    /// Inverse observed negative log likelihood Hessian.
    Hessian,
    /// Inverse outer product of per-observation log density scores.
    OuterProduct,
    /// Inverse Hessian on both sides of the score cross product.
    Sandwich,
}

/// Identification objective for independent or temporally distinct structural components.
///
/// Use SOBI for distinct serial covariance patterns, JADE for fourth
/// cumulants and a likelihood when marginal families are defensible.
/// Discrepancy minimization uses empirical dependence directly. Objective
/// values from different criteria have different scales.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SeparationMethod {
    /// Symmetric FastICA fixed point with a tanh nonlinearity.
    FastIca,
    /// Joint diagonalization of the full symmetric fourth cumulant tensor.
    Jade,
    /// Second-order blind identification with symmetrized lagged covariances.
    Sobi {
        /// Nonempty list of distinct positive lags in observation periods. Each lag
        /// must leave at least two aligned pairs.
        lags: Vec<usize>,
    },
    /// Minimize summed squared distance covariance across successive partitions.
    DistanceCovariance,
    /// Minimize joint Gaussian-kernel dHSIC using unit bandwidth.
    Hsic,
    /// Minimize the empirical CDF squared independence discrepancy.
    CramerVonMises,
    /// Independent centered Student marginals scaled to unit variance.
    Student {
        /// Degrees of freedom strictly greater than two in shock order.
        degrees: Vec<f64>,
        /// Treat the degrees as starting values and estimate them jointly, default false.
        #[serde(default)]
        estimate: bool,
    },
    /// Independent skew-normal marginals standardized to zero mean and unit variance.
    SkewNormal {
        /// One finite shape per shock. At most one may be zero, denoting a Gaussian.
        shapes: Vec<f64>,
        /// Estimate shapes jointly from the supplied starting values, default false.
        #[serde(default)]
        estimate: bool,
    },
    /// Two centered Gaussian scales per shock, normalized to pooled unit variance.
    NormalMixture {
        /// First component weight strictly between zero and one for each shock.
        probabilities: Vec<f64>,
        /// Second-to-first component standard deviation ratio above one for each shock.
        ratios: Vec<f64>,
        /// Estimate weights and ratios jointly from starting values, default false.
        #[serde(default)]
        estimate: bool,
    },
    /// Logistic pseudo-likelihood on the unit variance scale.
    PseudoLikelihood,
    /// Covariance, mixed third and optionally mixed fourth moments.
    HigherMoments {
        /// Highest included moment order, three or four.
        order: usize,
        /// Use identity weighting or estimate an efficient second-step moment weight.
        weighting: MomentWeighting,
    },
    /// Lanne–Luoto asymmetric co-kurtoses and unit covariance conditions.
    LanneLuoto {
        /// Use identity weighting or estimate an efficient second-step moment weight.
        weighting: MomentWeighting,
    },
}

/// Identification controls and pooled reduced-form innovations.
///
/// Supply complete reduced-form residuals in their original units.
/// Whitening and demeaning are internal. Keep starts fixed when comparing
/// the same estimator across samples.
///
/// With k series, structural GMM requires more than k² dates. Likelihood
/// methods require more dates than parameters and support up to 32 parameters,
/// counting the k² linear coefficients and any estimated shape parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationSpec {
    /// One reduced-form series label per innovation column in input order.
    pub names: Vec<String>,
    /// Flat date-major innovations from a fitted VAR, at least eight rows and two to five columns.
    pub innovations: Vec<f64>,
    /// Distributional, higher-moment or lagged covariance objective.
    pub method: SeparationMethod,
    /// Deterministic rotations to evaluate, from 1 to 16 including the identity.
    pub starts: usize,
    /// Likelihood inference only. Omit for the inverse Hessian in parametric fits
    /// or sandwich covariance in logistic pseudo-likelihood. Other methods require omission.
    pub covariance: Option<SeparationCovariance>,
}

/// Outcome of one independent deterministic initialization.
///
/// Failed starts retain their reason in `error` and have no objective
/// or iteration count. Successful starts can still converge to different
/// local optima.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationStart {
    /// Zero-based starting orientation, with identity at index zero.
    pub start: usize,
    /// True only when both estimation and requested inference succeeded.
    pub converged: bool,
    /// Number of updates for a converged solution, absent after failure.
    pub iterations: Option<usize>,
    /// Minimized objective for ranking successful starts, absent after failure.
    pub objective: Option<f64>,
    /// Failure description when this start was discarded.
    pub error: Option<String>,
}

/// Structural innovations and impact mapping at the best converged start.
///
/// The unmixing matrix acts on innovations after subtracting `means`.
/// Component positions are statistical directions. Align signs and order
/// before comparing separate fits or attaching economic names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationFit {
    /// Number of complete innovation dates before any lag conditioning.
    pub n_obs: usize,
    /// Reduced-form variable labels in impact-row and innovation-column order.
    pub names: Vec<String>,
    /// Fitted method including any estimated marginal shapes.
    pub method: SeparationMethod,
    /// Sample means subtracted from the innovations.
    pub means: Vec<f64>,
    /// Pooled inverse Cholesky transform by whitened coordinate and reduced-form variable.
    pub whitening: Vec<Vec<f64>>,
    /// Contemporaneous effects in original units, variable by structural shock.
    pub impact: Vec<Vec<f64>>,
    /// Inverse impact mapping in shock by reduced-form variable order.
    pub unmixing: Vec<Vec<f64>>,
    /// Fitted independent components in date by structural shock order.
    pub shocks: Vec<Vec<f64>>,
    /// Selected zero-based start, first in case of equal objective.
    pub selected: usize,
    /// Diagnostics for each starting rotation in evaluation order, including failures.
    pub starts: Vec<SeparationStart>,
    /// Negative summed log density, GMM criterion, squared off-diagonal loss,
    /// negative squared excess-kurtosis sum for FastICA or independence discrepancy.
    pub objective: f64,
    /// Moment order for SOBI, JADE and GMM, absent for other criteria.
    pub moment_order: Option<usize>,
    /// GMM fit with weight, sandwich and any efficient Hansen test, absent for other methods.
    pub gmm: Option<MomentFit>,
    /// Likelihood labels for shock-major whitened forms then transformed shapes, empty otherwise.
    pub parameters: Vec<String>,
    /// Likelihood coefficients in optimizer coordinates, aligned with parameter names.
    pub coefficients: Vec<f64>,
    /// Sampling covariance in likelihood parameter order, absent outside likelihood estimation.
    pub covariance: Option<Vec<Vec<f64>>>,
    /// Likelihood covariance estimator when applicable. GMM uses its own sandwich.
    pub covariance_method: Option<SeparationCovariance>,
}

pub(super) struct Candidate {
    pub(super) rotation: Rotation,
    pub(super) method: SeparationMethod,
    pub(super) gmm: Option<MomentFit>,
    pub(super) parameters: Vec<String>,
    pub(super) coefficients: Vec<f64>,
    pub(super) covariance: Option<Matrix>,
    pub(super) covariance_method: Option<SeparationCovariance>,
}

impl Candidate {
    pub(super) fn new(rotation: Rotation, method: SeparationMethod) -> Self {
        Self {
            rotation,
            method,
            gmm: None,
            parameters: vec![],
            coefficients: vec![],
            covariance: None,
            covariance_method: None,
        }
    }
}

fn run(
    spec: &SeparationSpec,
    sample: &Sample,
    start: &Matrix,
    targets: &[Matrix],
) -> Result<Candidate> {
    let x = &sample.x;
    let rotation = match &spec.method {
        SeparationMethod::Jade | SeparationMethod::Sobi { .. } => diagonal::joint(targets, start)?,
        SeparationMethod::FastIca => diagonal::fast(x, start)?,
        SeparationMethod::DistanceCovariance => {
            dependence::minimize(x, start, Measure::Distance, spec.starts)?
        }
        SeparationMethod::Hsic => dependence::minimize(x, start, Measure::Hsic, spec.starts)?,
        SeparationMethod::CramerVonMises => {
            dependence::minimize(x, start, Measure::Cvm, spec.starts)?
        }
        SeparationMethod::HigherMoments { .. } | SeparationMethod::LanneLuoto { .. } => {
            return parametric::gmm(x, start, &spec.method);
        }
        _ => return parametric::likelihood(sample, start, spec),
    };
    Ok(Candidate::new(rotation, spec.method.clone()))
}

/// Estimate structural shock directions from fitted reduced-form innovations.
///
/// # Arguments
///
/// * `spec` - [`crate::SeparationSpec`] supplies at least eight complete dates
///   of fitted innovations for two to five named series. Flatten by date
///   then series, preserving original units. The pooled covariance must be
///   nonsingular. Select an objective and one to sixteen starting orientations,
///   including the identity. Only likelihood methods accept an explicit
///   covariance estimator. Specify any marginal shapes in shock order. Sign
///   and order are conventional unless constrained by marginal parameters.
///
/// # Returns
///
/// [`crate::SeparationFit`] stores the minimum-objective converged solution
/// and all start diagnostics. The impact maps shock columns to the original
/// series. Its inverse maps centered innovations to components by date.
///
/// # References
///
/// - Cardoso and Souloumiac (1993), [Blind beamforming for non-Gaussian signals](https://doi.org/10.1049/ip-f-2.1993.0054),
///   for cumulant diagonalization. JADE here retains all symmetric slices.
/// - Hyvärinen (1999), [Fast and robust fixed-point algorithms for independent component analysis](https://doi.org/10.1109/72.761722),
///   for fixed-point estimation. FastICA here uses symmetric updates and tanh.
/// - Lanne and Luoto (2021), [GMM Estimation of Non-Gaussian Structural Vector Autoregression](https://doi.org/10.1080/07350015.2019.1629940),
///   for the asymmetric co-kurtosis restrictions.
///
/// # Examples
///
/// Estimate a fourth-cumulant rotation and check the resulting components
/// for dependence. Flatten the date rows in their existing order.
///
/// ```
/// use finstack_quant_econ::{SeparationMethod, SeparationSpec, ShockTestsSpec, separate, shock_tests};
///
/// let fit = separate(&SeparationSpec {
///     names: vec!["output".into(), "rate".into()],
///     innovations: vec![
///         -1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.,
///     ],
///     method: SeparationMethod::Jade, starts: 1, covariance: None,
/// })?;
/// let checks = shock_tests(&ShockTestsSpec {
///     names: vec!["component_1".into(), "component_2".into()],
///     shocks: fit.shocks.into_iter().flatten().collect(),
///     permutations: 31, seed: 97, level: 0.05,
/// })?;
/// assert_eq!(checks.n_obs, 8);
/// assert_eq!(checks.pairs.len(), 1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects unsupported dimensions, singular covariance, invalid method options,
/// excessive work or absence of any converged solution.
pub fn separate(spec: &SeparationSpec) -> Result<SeparationFit> {
    let (n_obs, k) = validate(&spec.names, &spec.innovations)?;
    if !(1..=16).contains(&spec.starts) {
        return Err(invalid("use 1 to 16 structural starts"));
    }
    check_work(
        n_obs.saturating_mul(k * k * spec.starts * 400),
        "structural estimation",
    )?;
    parametric::validate(spec, k)?;
    let sample = Sample::new(&spec.innovations, k)?;
    let targets = match &spec.method {
        SeparationMethod::Jade => diagonal::jade(&sample.x)?,
        SeparationMethod::Sobi { lags } => diagonal::sobi(&sample.x, lags)?,
        _ => vec![],
    };
    let mut rng = Pcg64Rng::new(97, 0);
    let mut starts = Vec::new();
    let mut best: Option<(usize, Candidate)> = None;
    for start in 0..spec.starts {
        let mut c = Matrix::identity(k, k);
        if start != 0 {
            for i in 0..k {
                for j in i + 1..k {
                    rotate(&mut c, i, j, (rng.uniform() - 0.5) * std::f64::consts::PI);
                }
            }
        }
        let mut record = SeparationStart {
            start,
            converged: false,
            iterations: None,
            objective: None,
            error: None,
        };
        match run(spec, &sample, &c, &targets) {
            Ok(candidate) if candidate.rotation.objective.is_finite() => {
                record.converged = true;
                record.iterations = Some(candidate.rotation.iterations);
                record.objective = Some(candidate.rotation.objective);
                if best
                    .as_ref()
                    .is_none_or(|(_, v)| candidate.rotation.objective < v.rotation.objective)
                {
                    best = Some((start, candidate));
                }
            }
            Ok(_) => record.error = Some("nonfinite separation criterion".into()),
            Err(e) => record.error = Some(e.to_string()),
        }
        starts.push(record);
    }
    let (selected, fit) =
        best.ok_or_else(|| failure(&format!("no converged shock decomposition: {starts:?}")))?;
    let (impact, unmixing, shocks) = sample.decompose(&fit.rotation.c)?;
    if let Some(v) = &fit.covariance {
        check_finite(v.iter())?;
    }
    let moment_order = match spec.method {
        SeparationMethod::LanneLuoto { .. } | SeparationMethod::Jade => Some(4),
        SeparationMethod::HigherMoments { order, .. } => Some(order),
        SeparationMethod::Sobi { .. } => Some(2),
        _ => None,
    };
    Ok(SeparationFit {
        n_obs,
        names: spec.names.clone(),
        method: fit.method,
        means: sample.mean,
        whitening: rows_of(&sample.whitening),
        impact: rows_of(&impact),
        unmixing: rows_of(&unmixing),
        shocks: rows_of(&shocks),
        selected,
        starts,
        objective: fit.rotation.objective,
        moment_order,
        gmm: fit.gmm,
        parameters: fit.parameters,
        coefficients: fit.coefficients,
        covariance: fit.covariance.as_ref().map(rows_of),
        covariance_method: fit.covariance_method,
    })
}
