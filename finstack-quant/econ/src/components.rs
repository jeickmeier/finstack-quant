//! Prediction-error maximum likelihood for unobserved components.
//!
//! The built-in designs are special cases of the shared linear state filter.
//! The optimizer sees the same initialization, missing-cell pattern and
//! Gaussian normalization as the reported conditional state estimates.

use crate::{
    KalmanSpec, LinearStateFit, LinearStateSpec, StateInitialization, check_finite, check_names,
    check_work, check_workspace, ensure_finite_computation, linear_states,
    linear_states::state_likelihood, optimize,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{asin, sin},
        linalg::cholesky_pivoted,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::BTreeSet};

/// Univariate measurements and independent process variances for a built-in state model.
///
/// The model determines the state dimension. Supply one mean and process
/// variance per state and a square initial covariance in that same order.
/// Only univariate observations are supported by the built-in models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentData {
    /// Equally spaced scalar responses in chronological order. A null skips
    /// measurement updating but keeps the state transition for that date.
    pub y: Vec<Option<f64>>,
    /// One finite prior mean per state before the first measurement, in the
    /// order defined by the selected model and in that state’s units.
    pub initial_mean: Vec<f64>,
    /// Prior covariance before the first update, a row-major k × k matrix for k
    /// states. Each entry has the product units of its row and column states.
    pub initial_covariance: Vec<f64>,
    /// Nonnegative innovation variances per period, one per state. Automatic
    /// estimation optimizes positive entries and keeps zero entries fixed.
    pub process_variance: Vec<f64>,
    /// Positive observation noise variance in squared response units.
    pub measurement_variance: f64,
    /// Prior policy. Defaults to the explicit moments supplied above.
    #[serde(default)]
    pub initialization: Option<StateInitialization>,
    /// Future observation periods to predict after the sample, default zero.
    #[serde(default)]
    pub horizon: usize,
}

/// A built-in unobserved-component model or an explicitly parameterized linear system.
///
/// Choose a level or trend for fixed observation loadings and a drifting
/// regression for dated predictors. Custom systems can include several
/// measurements and require explicit parameter targets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentModel {
    /// Scalar random walk observed with additive noise.
    Level {
        /// One state named level in response units.
        data: ComponentData,
    },
    /// The next level adds the current slope and the slope follows a random walk.
    Trend {
        /// State order is level then slope in response units per period.
        data: ComponentData,
    },
    /// Independent random-walk coefficients multiplying known predictors.
    Drifting {
        /// Response and initial coefficient moments in predictor order.
        data: ComponentData,
        /// Unique coefficient labels. Include a constant explicitly if needed.
        names: Vec<String>,
        /// One finite predictor row per date, including missing outcomes and
        /// forecast dates. Supply one column per entry in `names`, in that order.
        /// Slopes are response units per unit of the predictor.
        x: Vec<Vec<f64>>,
    },
    /// Fully specified system using the timing conventions of linear_states.
    Custom {
        /// One unique, nonblank label per state in the supplied system order.
        names: Vec<String>,
        /// Base system, observations, mask, initialization and forecasts.
        /// The supplied parameter mappings replace the targeted entries.
        spec: Box<LinearStateSpec>,
    },
}

/// Vector or row-major matrix updated by an affine parameter mapping.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ComponentMatrix {
    /// First predicted state mean when determined by the supplied prior.
    InitialMean,
    /// First predicted covariance when determined by the supplied prior.
    InitialCovariance,
    /// State transition from date t to t+1.
    Transition,
    /// Deterministic drift per state per period.
    StateOffset,
    /// Covariance of shocks entering the next state.
    ProcessCovariance,
    /// Fixed measurement loadings, unavailable with dated loadings.
    Observation,
    /// Dated measurement loadings, stacked in chronological row-major blocks.
    /// A shared parameter may also update missing dates and forecast rows.
    ObservationPath,
    /// Measurement intercepts in observed units, one per series in measurement order.
    ObservationOffset,
    /// Measurement noise covariance before explicit diagonal regularization.
    MeasurementCovariance,
    /// State by measurement shock covariance for shocks at date t. Requires a supplied block.
    Cross,
}

fn one() -> f64 {
    1.
}

/// A system entry set to offset plus scale times its parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentTarget {
    /// Which vector, matrix or sequence of matrices receives the value.
    pub matrix: ComponentMatrix,
    /// Zero-based flat row-major index. For a symmetric covariance the
    /// transposed entry is also set. Supply only one of the pair.
    pub index: usize,
    /// Finite nonzero multiplier converting parameter to entry units. Default one.
    #[serde(default = "one")]
    pub scale: f64,
    /// Constant in entry units added after scaling, default zero.
    #[serde(default)]
    pub offset: f64,
}

/// One scalar likelihood parameter, optionally shared by multiple system entries.
///
/// Sharing a parameter ties the target entries across the optimization.
/// Bounds constrain the parameter itself. The implied covariance and other
/// system restrictions apply after all target assignments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentParameter {
    /// Unique nonempty parameter label in the reported order.
    pub name: String,
    /// Finite starting value strictly inside all supplied bounds.
    pub start: f64,
    /// Inclusive finite minimum in parameter units. Omit for no lower bound.
    #[serde(default)]
    pub lower: Option<f64>,
    /// Inclusive finite maximum in parameter units. Omit for no upper bound.
    #[serde(default)]
    pub upper: Option<f64>,
    /// Distinct affine assignments. Every parameter must affect the likelihood.
    pub targets: Vec<ComponentTarget>,
}

/// State equations and free parameters for Gaussian likelihood fitting.
///
/// Choose the state order before assigning targets. Each named parameter can
/// update several entries through affine maps. Distinct parameters must not
/// write to the same entry, including its mirror in a symmetric covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentsSpec {
    /// Observation data, state structure, priors and forecast horizon.
    pub model: ComponentModel,
    /// Up to 32 named parameters. If omitted or empty for a built-in model,
    /// estimate measurement variance then the positive process variances.
    /// Custom systems require explicit parameters. Untargeted entries stay fixed.
    #[serde(default)]
    pub parameters: Vec<ComponentParameter>,
}

/// Likelihood optimum and state estimates conditional on that optimum.
///
/// The score and estimate vectors use `parameter_names` order. A solution
/// can lie on a boundary. Check `at_bound` and the projected score before
/// interpreting the unprojected derivatives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentsFit {
    /// Labels for state coordinates in every reported moment.
    pub state_names: Vec<String>,
    /// Parameter order shared by estimates and scores.
    pub parameter_names: Vec<String>,
    /// Estimated parameter values in the units of their starting values.
    pub estimates: Vec<f64>,
    /// Derivatives of the average log likelihood per counted observation in
    /// original parameter units. At a bound this is an inward finite difference.
    pub scores: Vec<f64>,
    /// Largest absolute bound-projected score after scaling by parameter units.
    pub max_projected_score: f64,
    /// Names of parameters estimated exactly at finite bounds.
    pub at_bound: Vec<String>,
    /// Total Gaussian log likelihood including its normalization constants.
    pub log_likelihood: f64,
    /// Observed scalar contributions after initialization losses.
    pub likelihood_terms: usize,
    /// Number of completed BFGS updates, with a maximum of 300.
    pub iterations: usize,
    /// Likelihood evaluations for optimization and independent optimality checks.
    pub evaluations: usize,
    /// Complete fitted system, ready to replay with linear_states.
    pub fitted: LinearStateSpec,
    /// Conditional predicted, filtered, smoothed and forecast moments.
    pub fit: LinearStateFit,
}

fn variance_parameter(
    name: String,
    start: f64,
    matrix: ComponentMatrix,
    index: usize,
) -> ComponentParameter {
    ComponentParameter {
        name,
        start,
        lower: Some(0.),
        upper: None,
        targets: vec![ComponentTarget {
            matrix,
            index,
            scale: 1.,
            offset: 0.,
        }],
    }
}

struct Design {
    names: Vec<String>,
    model: LinearStateSpec,
    parameters: Vec<ComponentParameter>,
}

fn target_count(parameters: &[ComponentParameter]) -> usize {
    parameters
        .iter()
        .fold(0usize, |n, p| n.saturating_add(p.targets.len()))
}

// Bound allocations before copying the request. The full history and
// optimization costs are charged after constructing the validated design.
fn check_request(spec: &ComponentsSpec) -> Result<()> {
    if spec.parameters.len() > optimize::MAX_PARAMETERS {
        return Err(Error::Validation(
            "Components allow at most 32 free parameters".into(),
        ));
    }
    let targets = target_count(&spec.parameters);
    let (names, initialization, cells): (&[String], _, _) = match &spec.model {
        ComponentModel::Custom { names, spec } => {
            let base = &spec.system;
            let sizes = [
                spec.y.len(),
                spec.observed.len(),
                spec.cross.as_ref().map_or(0, Vec::len),
                spec.observation_path.as_ref().map_or(0, Vec::len),
                base.initial_mean.len(),
                base.initial_covariance.len(),
                base.transition.len(),
                base.state_offset.len(),
                base.process_covariance.len(),
                base.observation.len(),
                base.observation_offset.len(),
                base.measurement_covariance.len(),
            ];
            (
                names,
                Some(&spec.initialization),
                sizes.into_iter().fold(0usize, usize::saturating_add),
            )
        }
        ComponentModel::Drifting { data, names, .. } => (names, data.initialization.as_ref(), 0),
        ComponentModel::Level { data } | ComponentModel::Trend { data } => {
            (&[], data.initialization.as_ref(), 0)
        }
    };
    let diffuse = match initialization {
        Some(StateInitialization::Diffuse { states }) => states.len(),
        _ => 0,
    };
    let labels = names
        .iter()
        .chain(spec.parameters.iter().map(|p| &p.name))
        .fold(0usize, |n, s| n.saturating_add(s.len()).saturating_add(8));
    check_workspace(
        cells
            .saturating_mul(4)
            .saturating_add(diffuse)
            .saturating_add(labels)
            .saturating_add(targets.saturating_mul(16)),
    )
}

impl Design {
    fn new(spec: &ComponentsSpec) -> Result<Self> {
        use ComponentModel::*;
        check_request(spec)?;
        let (data, names, x) = match &spec.model {
            Level { data } => (data, vec!["level".into()], None),
            Trend { data } => (data, vec!["level".into(), "slope".into()], None),
            Drifting { data, names, x } => (data, names.clone(), Some(x)),
            Custom { names, spec: base } => {
                if spec.parameters.is_empty()
                    || names.len() != base.system.initial_mean.len()
                    || names.is_empty()
                {
                    return Err(Error::Validation(
                        "Custom systems require state labels and explicit parameters".into(),
                    ));
                }
                check_names(names, false)?;
                return Ok(Self {
                    names: names.clone(),
                    model: (**base).clone(),
                    parameters: spec.parameters.clone(),
                });
            }
        };
        check_names(&names, false)?;
        let k = names.len();
        let n = data.y.len();
        if k == 0
            || n == 0
            || data.initial_mean.len() != k
            || k.checked_mul(k) != Some(data.initial_covariance.len())
            || data.process_variance.len() != k
            || data
                .process_variance
                .iter()
                .any(|&v| v < 0. || !v.is_finite())
            || !data.measurement_variance.is_finite()
            || data.measurement_variance <= 0.
        {
            return Err(Error::Validation("Components require observations, aligned priors, nonnegative process variances and positive measurement variance".into()));
        }
        check_workspace(
            (n.saturating_add(data.horizon))
                .saturating_mul(k)
                .saturating_mul(k)
                .saturating_mul(12),
        )?;
        let mut observation = vec![0.; k];
        observation[0] = 1.;
        let observation_path = if let Some(rows) = x {
            if n.checked_add(data.horizon) != Some(rows.len()) || rows.iter().any(|r| r.len() != k)
            {
                return Err(Error::Validation(
                    "Drifting regressions need a predictor row per sample and forecast date".into(),
                ));
            }
            check_finite(rows.iter().flatten())?;
            observation.copy_from_slice(&rows[0]);
            Some(rows.iter().flatten().copied().collect())
        } else {
            None
        };
        let mut transition = vec![0.; k * k];
        let mut process_covariance = vec![0.; k * k];
        let mut parameters = spec.parameters.clone();
        if parameters.is_empty() {
            parameters.push(variance_parameter(
                "measurement_variance".into(),
                data.measurement_variance,
                ComponentMatrix::MeasurementCovariance,
                0,
            ));
        }
        for (i, &v) in data.process_variance.iter().enumerate() {
            let index = i * (k + 1);
            transition[index] = 1.;
            process_covariance[index] = v;
            if spec.parameters.is_empty() && v > 0. {
                parameters.push(variance_parameter(
                    format!("{}_variance", names[i]),
                    v,
                    ComponentMatrix::ProcessCovariance,
                    index,
                ));
            }
        }
        if matches!(&spec.model, Trend { .. }) {
            transition[1] = 1.;
        }
        let model = LinearStateSpec {
            system: KalmanSpec {
                initial_mean: data.initial_mean.clone(),
                initial_covariance: data.initial_covariance.clone(),
                transition,
                state_offset: vec![0.; k],
                process_covariance,
                observation,
                observation_offset: vec![0.],
                measurement_covariance: vec![data.measurement_variance],
                horizon: data.horizon,
            },
            y: data.y.iter().map(|y| y.unwrap_or_default()).collect(),
            observed: data.y.iter().map(Option::is_some).collect(),
            initialization: data
                .initialization
                .clone()
                .unwrap_or(StateInitialization::Explicit),
            cross: None,
            observation_path,
            regularization: 0.,
        };
        Ok(Self {
            names,
            model,
            parameters,
        })
    }
}

impl ComponentMatrix {
    fn entries(self, model: &mut LinearStateSpec) -> Result<&mut [f64]> {
        use ComponentMatrix::*;
        let base = &mut model.system;
        let missing = || Error::Validation(format!("Unavailable target block {self:?}"));
        Ok(match self {
            InitialMean => &mut base.initial_mean,
            InitialCovariance => &mut base.initial_covariance,
            Transition => &mut base.transition,
            StateOffset => &mut base.state_offset,
            ProcessCovariance => &mut base.process_covariance,
            Observation => &mut base.observation,
            ObservationPath => model.observation_path.as_deref_mut().ok_or_else(missing)?,
            ObservationOffset => &mut base.observation_offset,
            MeasurementCovariance => &mut base.measurement_covariance,
            Cross => model.cross.as_deref_mut().ok_or_else(missing)?,
        })
    }

    fn symmetric_size(self, model: &LinearStateSpec) -> Option<usize> {
        match self {
            Self::InitialCovariance | Self::ProcessCovariance => {
                Some(model.system.initial_mean.len())
            }
            Self::MeasurementCovariance => Some(model.system.observation_offset.len()),
            _ => None,
        }
    }
}

impl ComponentParameter {
    fn check(&self) -> Result<()> {
        if self.targets.is_empty()
            || !self.start.is_finite()
            || self
                .lower
                .is_some_and(|lo| !lo.is_finite() || lo >= self.start)
            || self
                .upper
                .is_some_and(|hi| !hi.is_finite() || hi <= self.start)
            || !self.scale().is_finite()
        {
            return Err(Error::Validation("Each parameter needs targets and a finite starting point strictly inside finite bounds".into()));
        }
        Ok(())
    }

    fn scale(&self) -> f64 {
        match (self.lower, self.upper) {
            (Some(lo), Some(hi)) => hi - lo,
            (Some(lo), None) => self.start - lo,
            (None, Some(hi)) => hi - self.start,
            (None, None) => self.start.abs().max(1.),
        }
    }

    // Squared distance transforms make finite endpoints attainable. The
    // separate score test below works in physical units even at these points.
    fn initial(&self) -> f64 {
        match (self.lower, self.upper) {
            (Some(lo), Some(_)) => asin(((self.start - lo) / self.scale()).sqrt()),
            (None, None) => 0.,
            _ => 1.,
        }
    }

    fn value(&self, u: f64) -> f64 {
        let scale = self.scale();
        match (self.lower, self.upper) {
            (Some(lo), Some(hi)) => {
                let s = sin(u);
                (lo + scale * (s * s)).clamp(lo, hi)
            }
            (Some(lo), None) => lo + scale * u * u,
            (None, Some(hi)) => hi - scale * u * u,
            (None, None) => self.start + scale * u,
        }
    }
}

impl Design {
    fn validate_targets(&mut self) -> Result<Vec<String>> {
        let names: Vec<_> = self.parameters.iter().map(|p| p.name.clone()).collect();
        if !(1..=optimize::MAX_PARAMETERS).contains(&names.len()) {
            return Err(Error::Validation(
                "Components need between one and 32 free parameters".into(),
            ));
        }
        check_names(&names, false)?;
        let k = self.names.len();
        let mut entries = BTreeSet::new();
        for par in &self.parameters {
            par.check()?;
            if par.targets.iter().all(|t| {
                t.matrix == ComponentMatrix::ObservationPath
                    && !self
                        .model
                        .observed
                        .get(t.index / k)
                        .copied()
                        .unwrap_or(false)
            }) {
                return Err(Error::Validation(
                    "Parameter affects only missing or future measurement rows".into(),
                ));
            }
            for t in &par.targets {
                use ComponentMatrix::*;
                if !t.offset.is_finite() || !t.scale.is_finite() || t.scale == 0. {
                    return Err(Error::Validation(
                        "Parameter mappings require finite offsets and nonzero finite scales"
                            .into(),
                    ));
                }
                let inactive = match t.matrix {
                    InitialMean => match &self.model.initialization {
                        StateInitialization::Stationary => true,
                        StateInitialization::Diffuse { states } => states.contains(&t.index),
                        _ => false,
                    },
                    InitialCovariance => match &self.model.initialization {
                        StateInitialization::Stationary
                        | StateInitialization::LargeVariance { .. } => true,
                        StateInitialization::Diffuse { states } => {
                            states.contains(&(t.index / k)) || states.contains(&(t.index % k))
                        }
                        StateInitialization::Explicit => false,
                    },
                    Observation => self.model.observation_path.is_some(),
                    _ => false,
                };
                let width = t.matrix.symmetric_size(&self.model);
                let len = t.matrix.entries(&mut self.model)?.len();
                if inactive || t.index >= len || !entries.insert((t.matrix, t.index)) {
                    return Err(Error::Validation(
                        "Inactive, duplicate or out-of-range component target".into(),
                    ));
                }
                if let Some(d) = width {
                    if d == 0 || d.checked_mul(d) != Some(len) {
                        return Err(Error::Validation(
                            "Target covariance has invalid dimensions".into(),
                        ));
                    }
                    let mirror = (t.index % d) * d + t.index / d;
                    if mirror != t.index && !entries.insert((t.matrix, mirror)) {
                        return Err(Error::Validation(
                            "Overlapping symmetric covariance targets".into(),
                        ));
                    }
                }
            }
        }
        Ok(names)
    }

    fn assigned(&self, values: &[f64]) -> Result<LinearStateSpec> {
        let mut model = self.model.clone();
        for (p, &value) in self.parameters.iter().zip(values) {
            for target in &p.targets {
                let assigned = ensure_finite_computation(
                    target.offset + target.scale * value,
                    "Nonfinite component assignment",
                )?;
                let width = target.matrix.symmetric_size(&model);
                let cells = target.matrix.entries(&mut model)?;
                let index = target.index;
                cells[index] = assigned;
                if let Some(d) = width {
                    cells[(index % d) * d + index / d] = assigned;
                }
            }
        }
        Ok(model)
    }
}

struct Likelihood {
    design: Design,
    evaluations: Cell<usize>,
    cost: usize,
    terms: usize,
}

impl Likelihood {
    fn new(spec: &ComponentsSpec) -> Result<(Self, Vec<String>)> {
        let mut design = Design::new(spec)?;
        let names = design.validate_targets()?;
        let model = &design.model;
        let k = design.names.len();
        let m = model.system.observation_offset.len();
        if m == 0 || model.y.len() != model.observed.len() || !model.y.len().is_multiple_of(m) {
            return Err(Error::Validation(
                "Expected complete date blocks and one mask per scalar observation".into(),
            ));
        }
        let loss = match &model.initialization {
            StateInitialization::Diffuse { states } => states.len(),
            _ => 0,
        };
        let terms = model
            .observed
            .iter()
            .filter(|&&flag| flag)
            .count()
            .saturating_sub(loss);
        if terms <= names.len() {
            return Err(Error::Validation(
                "Need more likelihood contributions than free parameters after initialization"
                    .into(),
            ));
        }
        let dates = model.y.len() / m;
        let size = if model.cross.is_some() {
            k.saturating_mul(2).saturating_add(m)
        } else {
            k.saturating_add(m)
        };
        let stationary = if matches!(model.initialization, StateInitialization::Stationary) {
            k.saturating_pow(3).saturating_mul(129)
        } else {
            0
        };
        let cost = dates
            .saturating_add(model.system.horizon)
            .saturating_mul(size.saturating_pow(3))
            .saturating_add(stationary)
            .saturating_add(target_count(&design.parameters));
        check_work(
            cost.saturating_mul(1 + 2 * names.len() * names.len()),
            "Component likelihood",
        )?;
        check_workspace(
            size.saturating_pow(2)
                .saturating_mul(dates.saturating_add(model.system.horizon))
                .saturating_mul(16),
        )?;
        Ok((
            Self {
                design,
                cost,
                terms,
                evaluations: Cell::new(0),
            },
            names,
        ))
    }

    fn charge(&self) -> Result<()> {
        check_work(
            self.cost.saturating_mul(self.evaluations.get()),
            "Component likelihood",
        )
    }

    fn loss(&self, values: &[f64]) -> Result<f64> {
        self.evaluations
            .set(self.evaluations.get().saturating_add(1));
        self.charge()?;
        let model = self.design.assigned(values)?;
        let ll = state_likelihood(&model)?;
        ensure_finite_computation(-ll / self.terms as f64, "Nonfinite state likelihood")
    }

    fn physical(&self, u: &[f64]) -> Vec<f64> {
        self.design
            .parameters
            .iter()
            .zip(u)
            .map(|(p, &z)| p.value(z))
            .collect()
    }
}

// Audit the fitted score independently of the transform, starting objective
// scale and BFGS metric. On a constraint only an inward move is feasible.
const SCORE_TOLERANCE: f64 = 1e-5;
const DIFFERENCE_STEP: f64 = 1e-4;

struct ScoreCheck {
    index: usize,
    step: f64,
    second_difference: f64,
}

struct Certificate {
    scores: Vec<f64>,
    max_projected: f64,
    at_bound: Vec<String>,
}

fn unresolved() -> Error {
    Error::Computation("Component likelihood has unresolved curvature or no local optimum".into())
}

impl Likelihood {
    // At a finite endpoint check that the endpoint itself is feasible. A
    // covariance restriction can exclude it even though the scalar box does not.
    fn resolve_bounds(&self, values: &mut [f64], optimum: f64) -> Result<Vec<f64>> {
        let mut inward = vec![0.; values.len()];
        for (i, p) in self.design.parameters.iter().enumerate() {
            for (bound, sign) in [(p.lower, 1.), (p.upper, -1.)] {
                let Some(bound) = bound else { continue };
                if (values[i] - bound).abs() > 1e-8 * p.scale() {
                    continue;
                }
                let before = values[i];
                values[i] = bound;
                if self.loss(values).is_ok_and(|f| f <= optimum + 1e-11) {
                    inward[i] = sign;
                    break;
                }
                values[i] = before;
            }
        }
        self.charge()?;
        Ok(inward)
    }

    fn probe(&self, x: &[f64], i: usize, delta: f64) -> Result<f64> {
        let mut trial = x.to_vec();
        trial[i] += delta;
        let p = &self.design.parameters[i];
        if p.lower.is_some_and(|lo| trial[i] < lo)
            || p.upper.is_some_and(|hi| trial[i] > hi)
            || (trial[i] - x[i]).abs() == 0.
        {
            return Err(unresolved());
        }
        self.loss(&trial)
    }

    fn check_curvature(&self, x: &[f64], interior: &[ScoreCheck]) -> Result<()> {
        let d = interior.len();
        if d == 0 {
            return Ok(());
        }
        let mut info = vec![0.; d * d];
        for (i, pi) in interior.iter().enumerate() {
            // Require positive curvature separated from the numerical rank
            // threshold after normalizing out each parameter's physical units.
            info[i * d + i] = 1. - 1e-6;
            for (j, pj) in interior[..i].iter().enumerate() {
                let mixed = |a: f64, b: f64| {
                    let mut trial = x.to_vec();
                    trial[pi.index] += a * pi.step;
                    trial[pj.index] += b * pj.step;
                    self.loss(&trial).map_err(|_| unresolved())
                };
                let delta =
                    (mixed(1., 1.)? - mixed(1., -1.)?) - (mixed(-1., 1.)? - mixed(-1., -1.)?);
                let correlation =
                    0.25 * delta / pi.second_difference.sqrt() / pj.second_difference.sqrt();
                info[i * d + j] = correlation;
                info[j * d + i] = correlation;
            }
        }
        if !cholesky_pivoted(&info, d, 0.0).is_ok_and(|c| c.rank == d) {
            return Err(unresolved());
        }
        Ok(())
    }

    fn certify(&self, x: &[f64], inward: &[f64]) -> Result<Certificate> {
        let center = self.loss(x)?;
        let mut interior = Vec::new();
        let mut certificate = Certificate {
            scores: Vec::with_capacity(x.len()),
            max_projected: 0.,
            at_bound: vec![],
        };
        for (i, p) in self.design.parameters.iter().enumerate() {
            let direction = inward[i];
            let unit = match (p.lower, p.upper) {
                (Some(lo), None) if direction == 0. => x[i] - lo,
                (None, Some(hi)) if direction == 0. => hi - x[i],
                (None, None) => x[i].abs().max(p.scale()),
                _ => p.scale(),
            };
            let mut h = DIFFERENCE_STEP * unit;
            let mut probes = None;
            for _ in 0..14 {
                let a = if direction == 0. { h } else { direction * h };
                let b = if direction == 0. { -h } else { 2. * a };
                if let (Ok(above), Ok(other)) = (self.probe(x, i, a), self.probe(x, i, b)) {
                    probes = Some((above, other));
                    break;
                }
                h *= 0.5;
            }
            let (above, other) = probes.ok_or_else(unresolved)?;
            let right = above - center;
            let left = other - center;
            let (score, projected) = if direction == 0. {
                let second_difference = right + left;
                if second_difference <= 64. * f64::EPSILON * center.abs().max(1.) {
                    return Err(unresolved());
                }
                interior.push(ScoreCheck {
                    index: i,
                    step: h,
                    second_difference,
                });
                let score = (left - right) / (2. * h);
                (score, score.abs())
            } else {
                let score = direction * (left - 4. * right) / (2. * h);
                if score.abs() * unit < SCORE_TOLERANCE
                    && left - 2. * right <= 64. * f64::EPSILON * center.abs().max(1.)
                {
                    return Err(unresolved());
                }
                certificate.at_bound.push(p.name.clone());
                (score, (direction * score).max(0.))
            };
            if !score.is_finite()
                || !unit.is_finite()
                || projected * unit > SCORE_TOLERANCE
                || right.min(left) < -1e-9
            {
                return Err(unresolved());
            }
            certificate.scores.push(score);
            certificate.max_projected = certificate.max_projected.max(projected * unit);
        }
        self.check_curvature(x, &interior)?;
        Ok(certificate)
    }
}

/// Fit unobserved components by Gaussian prediction-error maximum likelihood.
///
/// BFGS uses centered numerical gradients with up to 300 iterations. One-sided
/// bounds use squared distances and two-sided bounds use a squared sine.
/// An independent finite difference check in parameter units requires each
/// scaled projected score of the average log likelihood to be at most 1e-5.
/// The normalized observed information must be positive on interior coordinates.
/// This is a local optimization conditional on the stated initialization.
/// The reported smoother and forecasts use the fitted parameters throughout.
///
/// # Arguments
///
/// * `spec` - Choose a built-in or custom state model in [`crate::ComponentsSpec`].
///   Set initial moments before the first update and variances in squared coordinate
///   units. A drifting regression needs predictor rows even for missing and future
///   dates. An empty parameter list estimates measurement and positive process
///   variances for built-ins. Custom systems require explicit mappings.
///
/// # Returns
///
/// The [`crate::ComponentsFit`] includes parameter estimates, active bounds,
/// score checks and a fitted system for replay with [`crate::linear_states()`].
/// Filtered moments condition on measurements through each date but use
/// parameters estimated over the supplied sample. To reproduce historical
/// decisions, estimate on the vintage available at each cutoff.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ComponentData, ComponentModel, ComponentsSpec, components};
///
/// let values = [0.1, 1.4, -0.2, 2.8, 1.9, 3.2, 4.3, 2.6, 4.1, 4.4, 6.3, 4.2, 5.9, 6.7];
/// let data = ComponentData {
///     y: values.map(Some).to_vec(), initial_mean: vec![0.], initial_covariance: vec![1.],
///     measurement_variance: 1., process_variance: vec![0.5],
///     initialization: None, horizon: 2,
/// };
/// let fit = components(&ComponentsSpec {
///     model: ComponentModel::Level { data }, parameters: vec![],
/// })?;
/// assert_eq!(fit.parameter_names, ["measurement_variance", "level_variance"]);
/// assert_eq!(fit.fit.states.forecast_mean.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects inactive or overlapping mappings, invalid prior or shock moments,
/// insufficient observations, excessive work, nonconvergence, an unidentified
/// interior optimum or disagreement between optimization and final filtering.
///
/// # References
///
/// - Harvey (1989),
///   [Forecasting, Structural Time Series Models and the Kalman Filter](https://www.cambridge.org/core/books/forecasting-structural-time-series-models-and-the-kalman-filter/CE5E112570A56960601760E786A5E631).
pub fn components(spec: &ComponentsSpec) -> Result<ComponentsFit> {
    let (likelihood, parameter_names) = Likelihood::new(spec)?;
    let start: Vec<_> = likelihood
        .design
        .parameters
        .iter()
        .map(ComponentParameter::initial)
        .collect();
    // Propagate the actual validation error at the proposed start before
    // using infeasible trial values to drive the optimizer's line search.
    let initial = likelihood.loss(&likelihood.physical(&start))?;
    let outcome = optimize::minimize(&start, |u| {
        likelihood
            .loss(&likelihood.physical(u))
            .unwrap_or(f64::INFINITY)
    });
    likelihood.charge()?;
    let optimum = outcome?;
    let mut estimates = likelihood.physical(&optimum.point);
    let directions = likelihood.resolve_bounds(&mut estimates, optimum.value)?;
    let check = likelihood.certify(&estimates, &directions);
    likelihood.charge()?;
    let check = check?;
    let fitted = likelihood.design.assigned(&estimates)?;
    let fit = linear_states(&fitted)?;
    let log_likelihood = fit.states.log_likelihood;
    let final_cost = -log_likelihood / likelihood.terms as f64;
    if fit.likelihood_terms != likelihood.terms
        || !final_cost.is_finite()
        || final_cost > initial + 1e-10
        || (final_cost - optimum.value).abs() > 1e-9 * (1. + optimum.value.abs())
    {
        return Err(Error::Computation(
            "Component prediction-error likelihood failed final replay".into(),
        ));
    }
    Ok(ComponentsFit {
        state_names: likelihood.design.names,
        parameter_names,
        estimates,
        scores: check.scores,
        max_projected_score: check.max_projected,
        at_bound: check.at_bound,
        log_likelihood,
        likelihood_terms: likelihood.terms,
        iterations: optimum.iterations,
        evaluations: likelihood.evaluations.get(),
        fitted,
        fit,
    })
}
