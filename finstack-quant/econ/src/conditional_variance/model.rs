//! Public conditional variance models, inputs and results.
//!
//! The public filter and estimator share one convention for initialization,
//! diagnostics and forecasts. Keep the observed path separate from alternate
//! last shocks used to evaluate the news impact curve.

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
///
/// Use squared residuals for ARCH, GARCH and GJR, standardized shocks
/// for log-variance models and powered residual magnitudes for APARCH.
/// The returned variance always uses squared observation units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VarianceModel {
    /// Finite-order autoregression using only lagged squared residuals.
    Arch {
        /// Nonempty nonnegative shock loadings summing to less than one.
        alpha: Vec<f64>,
    },
    /// Stationary GARCH with nonnegative loadings summing to less than one.
    Garch {
        /// Nonempty nonnegative slopes on squared residuals, newest lag first.
        alpha: Vec<f64>,
        /// Nonempty nonnegative slopes on past conditional variances, newest first.
        beta: Vec<f64>,
    },
    /// Threshold GARCH, with negative-shock loading alpha + gamma.
    Gjr {
        /// Nonnegative slopes on squared positive shocks, one per shock lag.
        alpha: Vec<f64>,
        /// Extra slopes aligned to alpha, with nonnegative total negative-shock slopes.
        gamma: Vec<f64>,
        /// Nonnegative slopes on past variances, contributing to persistence alongside
        /// the sum of alpha plus half of gamma across shock lags.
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
        /// Nonnegative slopes on the sign-adjusted shock raised to `delta`.
        alpha: Vec<f64>,
        /// Sign effects in (−1,1), aligned to alpha, in |e| − gamma e.
        gamma: Vec<f64>,
        /// Nonnegative slopes on past conditional standard deviations raised to `delta`.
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
        /// Nonnegative loading on the previous squared shock minus permanent variance.
        alpha: f64,
        /// Nonnegative loading on the lagged gap between total and permanent variance.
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
        /// Loading on centered absolute standardized shocks before fractional weighting.
        alpha: f64,
        /// Loading on signed standardized shocks before fractional weighting.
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
    /// Gaussian innovations with mean zero and unit variance.
    Normal,
    /// Student t divided by its population standard deviation.
    StudentT {
        /// Finite degrees of freedom strictly above two, so the variance exists.
        nu: f64,
    },
    /// Exponential power density scaled to unit variance.
    GeneralizedError {
        /// Positive exponent, two for Gaussian and one for Laplace.
        shape: f64,
    },
}

/// Joint likelihood estimation controls. The initial states remain fixed.
///
/// Estimation needs at least twelve varying returns and at least two
/// more observations than free parameters. At most 32 parameters can be
/// estimated. Retain at least three FIGARCH or two FIEGARCH weights
/// when fitting fractional dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceEstimation {
    /// Estimate the common mean from its supplied starting value. When false,
    /// keep `mean` fixed and require varying squared shocks for non-log models.
    pub estimate_mean: bool,
    /// Estimate the Student degrees of freedom or generalized-error shape.
    /// Set false for Normal innovations or to hold the supplied shape fixed.
    pub estimate_shape: bool,
}

fn default_paths() -> usize {
    4096
}

/// Chronological inputs to [`crate::conditional_variance()`].
///
/// Use the same return scale for the data, mean and news shocks. Squared
/// quantities must use the corresponding variance scale. With estimation
/// omitted, the supplied values define the entire filter, including its start.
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
    /// Must be finite. Log models allow either sign, IGARCH permits zero and
    /// all other models require a strictly positive intercept.
    pub omega: f64,
    /// Lag equation and fixed parameters or estimation start.
    pub model: VarianceModel,
    /// Unit-variance shock law used for likelihood, moment corrections and simulation.
    pub distribution: VarianceLaw,
    /// Omit to filter at supplied parameters. Otherwise estimate all dynamics jointly.
    pub estimation: Option<VarianceEstimation>,
    /// Positive forecast count, starting with the first unobserved step.
    pub horizon: usize,
    /// Finite residuals in return units. Each independently replaces the final
    /// residual to measure one-step news impact. Use an empty vector to skip it.
    pub news: Vec<f64>,
    /// Seed for nonlinear forecast paths. Defaults to zero.
    #[serde(default)]
    pub seed: u32,
    /// Requested paths, at least one even for analytic forecasts. Defaults to 4096
    /// when deserializing. Only simulated forecasts consume the random stream.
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
    /// One Nyblom cumulative-score stability statistic per free parameter in `names` order.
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
    /// Fixed or estimated constant mean on the input return scale.
    pub mean: f64,
    /// Conditional intercept or log level in the model's natural units.
    pub omega: f64,
    /// Lag coefficients and equation used in the final filter, after any estimation.
    pub model: VarianceModel,
    /// Final standardized innovation law, including fitted shape when requested.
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
    /// Joint likelihood inference, absent for fixed parameters or unusable curvature.
    pub inference: Option<VarianceInference>,
    /// Joint sign and size bias diagnostic on standardized residuals when estimable.
    pub sign_bias: Option<DiagnosticFit>,
    /// Expected one-period variance in squared return units from horizon one.
    /// Entries are absent from the first divergent exponential moment onward.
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
///
/// * `spec` - [`crate::ConditionalVarianceSpec`] with a nonempty series
///   of finite, equally spaced returns. Express the constant mean and any
///   replacement residuals in return units and the positive first variance
///   in squared units. Choose a lag equation and unit-variance shock law.
///   Omit `estimation` for fixed coefficients or supply it to use the
///   coefficients as starting values. Request at least one future period
///   and at least one path, even when the forecast is analytic.
///
/// # Returns
///
/// Filtered variances and standardized residuals in input order, plus one
/// forecast per horizon and one news impact per replacement shock. A missing
/// diagnostic or divergent forecast moment can leave the fit usable. Inspect
/// `warnings` and the optional entries in `forecasts`. Multi-step APARCH
/// with power other than two and log models requiring numerical moment
/// integration use simulation. Analytic forecasts report zero simulated paths.
///
/// # Errors
///
/// Rejects invalid lag dimensions, unstable parameters, missing required power moments,
/// nonpositive states, failed optimization and excessive resource requests.
///
/// # Examples
///
/// Filter at fixed coefficients and compare three alternative final shocks.
///
/// ```
/// use finstack_quant_econ::{ConditionalVarianceSpec, VarianceLaw, VarianceModel, conditional_variance};
///
/// let fit = conditional_variance(&ConditionalVarianceSpec {
///     y: vec![0.01, -0.015, 0.007, 0.002],
///     periods: None,
///     mean: 0.0,
///     initial_variance: 0.0001,
///     omega: 0.00002,
///     model: VarianceModel::Arch { alpha: vec![0.3] },
///     distribution: VarianceLaw::Normal,
///     estimation: None,
///     horizon: 2,
///     news: vec![-0.02, 0.0, 0.02],
///     seed: 0,
///     paths: 4096,
/// })?;
/// assert_eq!(fit.news_impact.len(), 3);
/// assert_eq!(fit.simulated_paths, 0);
/// assert!(fit.inference.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle (1982), [Autoregressive Conditional Heteroscedasticity with Estimates of the Variance of United Kingdom Inflation](https://doi.org/10.2307/1912773).
/// * Bollerslev (1986), [Generalized autoregressive conditional heteroskedasticity](https://doi.org/10.1016/0304-4076(86)90063-1).
/// * Baillie, Bollerslev and Mikkelsen (1996), [Fractionally integrated generalized autoregressive conditional heteroskedasticity](https://doi.org/10.1016/S0304-4076(95)01749-6).
///   The FIGARCH expansion here retains a finite number of lags.
/// * Engle and Ng (1993), [Measuring and Testing the Impact of News on Volatility](https://doi.org/10.1111/j.1540-6261.1993.tb05127.x).
///   The news curve here holds the fitted history fixed through the final variance.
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
