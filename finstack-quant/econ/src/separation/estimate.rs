//! Deterministic multi-start estimation for non-Gaussian systems.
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SeparationMethod {
    /// Symmetric FastICA fixed point with a tanh nonlinearity.
    FastIca,
    /// Joint diagonalization of the full symmetric fourth cumulant tensor.
    Jade,
    /// Second-order blind identification with symmetrized lagged covariances.
    Sobi {
        /// Distinct positive lags in observation periods.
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
        /// Finite shape per shock, zero denotes a Gaussian.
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
        /// Identity or efficient two-step weighting.
        weighting: MomentWeighting,
    },
    /// Lanne–Luoto asymmetric co-kurtoses and unit covariance conditions.
    LanneLuoto {
        /// Identity or efficient two-step weighting.
        weighting: MomentWeighting,
    },
}

/// Identification controls and pooled reduced-form innovations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationSpec {
    /// Reduced-form labels in column order.
    pub names: Vec<String>,
    /// Flat date-major innovations from a fitted VAR, at least eight rows and two to five columns.
    pub innovations: Vec<f64>,
    /// Distributional, higher-moment or lagged covariance objective.
    pub method: SeparationMethod,
    /// Deterministic rotations to evaluate, from 1 to 16 including the identity.
    pub starts: usize,
    /// Likelihood covariance only. Defaults to Hessian or sandwich for logistic pseudo-likelihood.
    pub covariance: Option<SeparationCovariance>,
}

/// Outcome of one independent deterministic initialization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationStart {
    /// Zero-based start, with identity first.
    pub start: usize,
    /// True only when both estimation and requested inference succeeded.
    pub converged: bool,
    /// Number of updates on a successful run.
    pub iterations: Option<usize>,
    /// Minimized objective on a successful run, lower wins.
    pub objective: Option<f64>,
    /// Failure description when this start was discarded.
    pub error: Option<String>,
}

/// Structural innovations and impact mapping at the best converged start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeparationFit {
    /// Number of input observations.
    pub n_obs: usize,
    /// Variable labels in input order.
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
    /// Diagnostics for all initial rotations.
    pub starts: Vec<SeparationStart>,
    /// Negative summed log density, GMM criterion, squared off-diagonal loss,
    /// negative squared excess-kurtosis sum for FastICA or independence discrepancy.
    pub objective: f64,
    /// Highest moment order for GMM and cumulant methods.
    pub moment_order: Option<usize>,
    /// Full stage-eight moment fit including weight, sandwich and efficient Hansen test if applicable.
    pub gmm: Option<MomentFit>,
    /// Likelihood parameter labels, shock-major whitened linear forms then transformed shapes.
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
/// * `spec` - Labelled date-major VAR innovations, statistical criterion,
///   deterministic start count and optional likelihood inference convention.
///   Sign and order are conventional unless constrained by marginal parameters.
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
