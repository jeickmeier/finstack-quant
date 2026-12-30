//! Public conditional variance models, inputs and results.
use super::{
    dynamics::{Engine, Parameters},
    estimation, forecast,
};
use crate::{
    DiagnosticFit, DiagnosticSpec, DiagnosticTest, check_finite, check_work, check_workspace,
    regression_diagnostic,
};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditional variance equation. All arrays begin at lag one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VarianceModel {
    /// Finite-order autoregression in squared residuals.
    Arch {
        /// Nonempty nonnegative shock loadings summing to less than one.
        alpha: Vec<f64>,
    },
    /// Stationary GARCH with nonnegative loadings summing to less than one.
    Garch {
        /// Nonempty squared-residual slopes.
        alpha: Vec<f64>,
        /// Nonempty lagged conditional variance slopes.
        beta: Vec<f64>,
    },
    /// Threshold GARCH, with negative-shock loading alpha + gamma.
    Gjr {
        /// Nonnegative positive-shock slopes.
        alpha: Vec<f64>,
        /// Extra slopes aligned to alpha, with nonnegative total negative-shock slopes.
        gamma: Vec<f64>,
        /// Nonnegative lagged conditional variance slopes.
        beta: Vec<f64>,
    },
    /// Exponential GARCH with centered absolute and signed standardized shocks.
    Egarch {
        /// Slopes on |z| − E|z| by shock lag.
        alpha: Vec<f64>,
        /// Slopes on signed z, aligned to alpha.
        gamma: Vec<f64>,
        /// Stable lag polynomial for log conditional variance.
        beta: Vec<f64>,
    },
    /// Asymmetric power GARCH for volatility raised to delta.
    Aparch {
        /// Nonnegative transformed shock slopes.
        alpha: Vec<f64>,
        /// Sign effects in (−1,1), aligned to alpha, in |e| − gamma e.
        gamma: Vec<f64>,
        /// Nonnegative lagged powered volatility slopes.
        beta: Vec<f64>,
        /// Positive power, below Student degrees of freedom when applicable.
        delta: f64,
    },
    /// Integrated GARCH(1,1) with unit total persistence.
    Igarch {
        /// Squared shock slope in (0,1], leaving one minus alpha on lagged variance.
        alpha: f64,
    },
    /// Engle–Lee component GARCH with a permanent and transitory component.
    Component {
        /// Nonnegative transitory shock slope.
        alpha: f64,
        /// Nonnegative transitory variance slope.
        beta: f64,
        /// Permanent persistence above alpha + beta and below one.
        rho: f64,
        /// Permanent shock slope in `[0, beta]`.
        phi: f64,
        /// Fixed first permanent variance in squared return units.
        initial_component: f64,
    },
    /// FIGARCH(1,d,1) with a truncated ARCH infinity representation.
    Figarch {
        /// Short-run autoregressive coefficient in [0,(1−d)/2].
        phi: f64,
        /// Lagged variance coefficient in [0,d+phi], strictly below one.
        beta: f64,
        /// Fractional integration parameter in (0,1).
        d: f64,
        /// Positive number of retained squared-residual lags.
        truncation: usize,
    },
    /// Fractionally integrated log variance with centered absolute and signed shocks.
    Fiegarch {
        /// Slope on |z| − E|z|.
        alpha: f64,
        /// Signed standardized shock slope.
        gamma: f64,
        /// Persistence in (−1,1) of centered log variance.
        beta: f64,
        /// Fractional integration parameter in (0,0.5).
        d: f64,
        /// Positive number of fractional shock weights, counting lag one.
        truncation: usize,
    },
}

/// Symmetric standardized innovation family. Each density has unit variance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VarianceLaw {
    /// Standard normal.
    Normal,
    /// Student t divided by its population standard deviation.
    StudentT {
        /// Degrees of freedom above two.
        nu: f64,
    },
    /// Exponential power density scaled to unit variance.
    GeneralizedError {
        /// Positive exponent, two for Gaussian and one for Laplace.
        shape: f64,
    },
}

/// Joint likelihood estimation controls. The initial states remain fixed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceEstimation {
    /// Estimate the common mean from its supplied starting value.
    pub estimate_mean: bool,
    /// Estimate the Student degrees of freedom or generalized-error shape.
    pub estimate_shape: bool,
}

fn default_paths() -> usize {
    4096
}

/// Chronological returns, initial conditions and volatility model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionalVarianceSpec {
    /// Finite returns, one observation per consecutive model step.
    pub y: Vec<f64>,
    /// Optional strictly increasing labels, defaulting to zero-based row numbers.
    pub periods: Option<Vec<i32>>,
    /// Constant conditional mean in return units.
    pub mean: f64,
    /// First conditional variance, strictly positive in squared return units.
    pub initial_variance: f64,
    /// Intercept in variance units, powered volatility for APARCH, log variance
    /// for EGARCH, or the level around which FIEGARCH log variance evolves.
    pub omega: f64,
    /// Lag equation and fixed parameters or estimation start.
    pub model: VarianceModel,
    /// Symmetric standardized shock law.
    pub distribution: VarianceLaw,
    /// Omit to filter at supplied parameters. Otherwise estimate all dynamics jointly.
    pub estimation: Option<VarianceEstimation>,
    /// Positive forecast count, starting with the first unobserved step.
    pub horizon: usize,
    /// Residuals in return units replacing the final residual in the news curve.
    pub news: Vec<f64>,
    /// Seed for nonlinear forecast paths. Defaults to zero.
    #[serde(default)]
    pub seed: u32,
    /// Positive simulation count when needed. Defaults to 4096.
    #[serde(default = "default_paths")]
    pub paths: usize,
}

/// Observed-information and robust covariance in the original parameterization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceInference {
    /// Free parameters in matrix and score order, lags numbered from one.
    pub names: Vec<String>,
    /// Inverse observed negative log likelihood Hessian.
    pub hessian_covariance: Vec<Vec<f64>>,
    /// Independent-score sandwich covariance without a finite-sample correction.
    pub robust_covariance: Vec<Vec<f64>>,
    /// Observed-information standard errors in parameter units.
    pub hessian_errors: Vec<f64>,
    /// Sandwich standard errors in parameter units.
    pub robust_errors: Vec<f64>,
    /// Individual Nyblom cumulative-score stability statistics.
    pub stability: Vec<f64>,
    /// Joint Nyblom statistic, absent for singular score information.
    pub joint_stability: Option<f64>,
}

/// Fitted conditional variance, diagnostics and out-of-sample uncertainty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionalVarianceFit {
    /// Ordered input labels. A gap in labels never inserts missing observations.
    pub periods: Vec<i32>,
    /// Mean return in input units.
    pub mean: f64,
    /// Conditional intercept or log level in the model's natural units.
    pub omega: f64,
    /// Estimated or fixed variance dynamics.
    pub model: VarianceModel,
    /// Estimated or fixed innovation density.
    pub distribution: VarianceLaw,
    /// First conditional variance in squared return units.
    pub initial_variance: f64,
    /// Expected persistence, sum of log-variance slopes for EGARCH,
    /// permanent rho for component GARCH or fractional index d.
    pub persistence: f64,
    /// Filtered conditional variances in squared return units, including initialization.
    pub variance: Vec<f64>,
    /// Permanent variances by date for component GARCH, otherwise absent.
    pub component: Option<Vec<f64>>,
    /// Mean-adjusted returns in conditional standard deviation units.
    pub standardized_residuals: Vec<f64>,
    /// Total conditional log likelihood including the fixed initial state.
    pub log_likelihood: f64,
    /// Number of BFGS updates, zero when filtering.
    pub iterations: usize,
    /// Joint likelihood inference when estimated with usable curvature.
    pub inference: Option<VarianceInference>,
    /// Joint sign and size bias diagnostic on standardized residuals when estimable.
    pub sign_bias: Option<DiagnosticFit>,
    /// Expected variance at each future step, absent for divergent exponential moments.
    pub forecasts: Vec<Option<f64>>,
    /// Number of simulated paths, zero for analytic forecasts.
    pub simulated_paths: usize,
    /// One-step variance for each replacement residual, in supplied news order.
    pub news_impact: Vec<f64>,
    /// Unavailable diagnostics, divergent moments and finite truncation details.
    pub warnings: Vec<String>,
}

fn validate(spec: &ConditionalVarianceSpec) -> Result<()> {
    let n = spec.y.len();
    if n == 0
        || n > i32::MAX as usize
        || spec.horizon == 0
        || spec.paths == 0
        || !spec.mean.is_finite()
        || !spec.initial_variance.is_finite()
        || spec.initial_variance <= 0.
        || spec
            .periods
            .as_ref()
            .is_some_and(|dates| dates.len() != n || dates.windows(2).any(|w| w[1] <= w[0]))
    {
        return Err(Error::Validation("conditional variance requires finite mean, positive initialization and forecast controls, ordered aligned periods and nonempty returns".into()));
    }
    check_finite(spec.y.iter().chain(&spec.news))?;
    check_work(spec.paths, "conditional variance paths")?;
    let m = spec.model.memory();
    let count = n
        .saturating_add(spec.horizon)
        .saturating_add(spec.news.len());
    check_workspace(count.saturating_mul(18).saturating_add(m.saturating_mul(8)))?;
    check_work(
        count.saturating_mul(m.max(1)),
        "conditional variance recursion",
    )?;
    Ok(())
}

/// Filter or estimate a conditional variance process on complete chronological returns.
///
/// The supplied variance is the state at the first observation. Earlier
/// missing squared innovations use this same variance, with symmetric
/// signs and centered standardized shock effects. Forecasts condition
/// on all observed residuals. The news curve varies the final residual only.
///
/// # Arguments
/// * `spec` - Finite observations, initial state, variance equation, standardized
///   density, optional joint estimation, horizon, replacement residuals and simulation controls.
///
/// # Errors
/// Rejects invalid lag dimensions, unstable parameters, missing moments,
/// nonpositive states, failed optimization and excessive resource requests.
pub fn conditional_variance(spec: &ConditionalVarianceSpec) -> Result<ConditionalVarianceFit> {
    validate(spec)?;
    let mut warnings = Vec::new();
    let (params, iterations, inference) = if let Some(options) = spec.estimation {
        estimation::estimate(spec, options, &mut warnings)?
    } else {
        (Parameters::from_spec(spec), 0, None)
    };
    let engine = Engine::new(&params, spec.initial_variance)?;
    let trace = engine.filter(&spec.y)?;
    let standardized_residuals = trace
        .states
        .iter()
        .map(|s| s.residual.unwrap_or_default() / s.variance.sqrt())
        .collect::<Vec<_>>();
    let sign_bias = if standardized_residuals.len() >= 6 {
        let diag = DiagnosticSpec {
            test: DiagnosticTest::SignBias,
            y: standardized_residuals.clone(),
            x: None,
            additions: None,
            volatility: None,
            order: None,
            fit_df: None,
            epsilon: None,
        };
        match regression_diagnostic(&diag) {
            Ok(fit) => Some(fit),
            Err(Error::Validation(message)) => {
                warnings.push(format!("Sign bias unavailable: {message}"));
                None
            }
            Err(e) => return Err(e),
        }
    } else {
        warnings.push("Sign bias requires additional observations".into());
        None
    };
    let (forecasts, simulated_paths) =
        forecast::predict(&engine, &trace.states, spec, &mut warnings)?;
    let mut states = trace.states;
    let mut news_impact = Vec::with_capacity(spec.news.len());
    for &e in &spec.news {
        if let Some(last) = states.last_mut() {
            last.residual = Some(e);
        }
        news_impact.push(engine.next(&states)?.variance);
    }
    let component = matches!(params.model, VarianceModel::Component { .. })
        .then(|| states.iter().map(|s| s.component).collect());
    if matches!(
        params.model,
        VarianceModel::Figarch { .. } | VarianceModel::Fiegarch { .. }
    ) {
        warnings.push(format!(
            "Fractional shock filter truncated at {} lags",
            params.model.memory()
        ));
    }
    Ok(ConditionalVarianceFit {
        periods: spec
            .periods
            .clone()
            .unwrap_or_else(|| (0..spec.y.len() as i32).collect()),
        mean: params.mean,
        omega: params.omega,
        initial_variance: spec.initial_variance,
        persistence: engine.persistence,
        model: params.model,
        distribution: params.distribution,
        variance: states.iter().map(|s| s.variance).collect(),
        component,
        standardized_residuals,
        log_likelihood: neumaier_sum(trace.terms)?,
        iterations,
        inference,
        sign_bias,
        forecasts,
        simulated_paths,
        news_impact,
        warnings,
    })
}
