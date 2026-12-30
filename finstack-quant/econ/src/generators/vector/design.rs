//! Multivariate laws and their primitive innovation layouts.
//! Use a stationary law to obtain population moments. Integrated systems
//! report equilibrium errors and responses without a stationary level target.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Structural vector autoregression. Lag and shock histories before the first
/// draw are zero. Constants enter each equation as intercepts.
/// For a stationary law the truth map reports `mean`, `covariance` and
/// `innovation_covariance`. It reports `irf` and `fevd` from zero through the
/// requested horizon in horizon, response, shock order. Shares cumulate
/// through each horizon. `historical` uses date, response, shock order and
/// `deterministic` contains the remaining intercept effects by date then
/// response. Historical components and `shocks` are available for each
/// single-regime time series. All matrices are in row-major order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VectorLaw {
    /// Lag matrices A1 through Ap in ascending order, each square with the
    /// same dimension as `impact`. Rows are equations and columns are lagged
    /// variables. An empty list removes autoregressive feedback.
    pub ar: Vec<Vec<Vec<f64>>>,
    /// Square nonsingular contemporaneous shock loadings B. For a prescribed
    /// Gaussian innovation covariance supply its lower Cholesky factor.
    pub impact: Vec<Vec<f64>>,
    /// One intercept per equation in response units. Omit for zero intercepts.
    pub intercept: Option<Vec<f64>>,
    /// Last included impulse horizon, zero for impact only.
    pub horizon: usize,
}

/// Independent, centered, variance-one structural innovation marginal.
/// Each coordinate uses one standard normal driver, followed after the
/// primary block by one auxiliary driver per mixture or skew-normal margin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VectorInnovation {
    /// Use the primary standard normal coordinate directly.
    Gaussian,
    /// Transform the primary normal to a Student t with unit variance.
    Student {
        /// Finite degrees of freedom above two.
        df: f64,
    },
    /// Double exponential with scale one over the square root of two.
    Laplace,
    /// Two Gaussian components with common variance one before normalization.
    Mixture {
        /// Probability of the upper mode in (0, 1).
        probability: f64,
        /// Positive separation in component standard deviations.
        separation: f64,
    },
    /// Centered chi-square with three degrees of freedom.
    Skew,
    /// Combine an absolute normal and an auxiliary normal, then center and standardize.
    SkewNormal {
        /// Finite direct shape parameter. Zero gives a Gaussian.
        shape: f64,
    },
    /// Symmetric generalized error law with a shape-dependent variance adjustment.
    Ged {
        /// Power exponent in [0.25, 10]. Two gives a Gaussian.
        shape: f64,
    },
}

/// Conditional variances by shock. Each regime interpolates from unit
/// variances to the declared alternative. Markov and smooth switches read
/// an additional standard normal driver after the structural shocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VariancePath {
    /// Two-state Markov chain starting in the low state before date zero.
    Markov {
        /// One positive variance per shock in state one, in structural shock order.
        variances: Vec<f64>,
        /// Probability of remaining in state zero.
        stay_low: f64,
        /// Probability of remaining in state one.
        stay_high: f64,
    },
    /// Logistic transition driven by a Gaussian AR(1) with persistence 0.9.
    Smooth {
        /// One positive variance per shock at the upper endpoint of the logistic transition.
        variances: Vec<f64>,
        /// Positive steepness multiplying the latent state.
        speed: f64,
    },
    /// Switch from unit variances on a prespecified date, without another driver.
    External {
        /// Positive variances on and after the break.
        variances: Vec<f64>,
        /// First high-regime date, zero-based including burn-in.
        at: usize,
    },
    /// Independent unit-mean GARCH(1,1) variances starting at one.
    Garch {
        /// Nonnegative weight on the previous scaled structural shock squared.
        alpha: f64,
        /// Nonnegative persistence with alpha plus beta below one.
        beta: f64,
    },
}

/// Multivariate designs. Observations are chronological with variables
/// x1, x2, … in equation order unless otherwise indicated. Latent series
/// in truth include burn-in. All stochastic recursions start from zero
/// unless explicitly specified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VectorDesign {
    /// Stationary Gaussian VAR with structural shocks in declared order.
    Var {
        /// Lag and impact coefficients with a common population response horizon.
        law: VectorLaw,
    },
    /// Stationary vector system with independent standardized shocks.
    Independent {
        /// Stationary dynamics and impact applied to the independent shocks.
        law: VectorLaw,
        /// One marginal per structural shock, ordered like the impact columns.
        margins: Vec<VectorInnovation>,
    },
    /// Conditional variance shifts. IRF and FEVD use unit structural
    /// variances under the `reference_` prefix. Truth also reports the
    /// realized conditional `variances` and regime `weight` when applicable.
    Heteroskedastic {
        /// Stationary baseline dynamics for the unit-variance reference responses.
        law: VectorLaw,
        /// Conditional variance rule applied to the structural shocks before mixing.
        path: VariancePath,
    },
    /// Structural VARMA allowing nonfundamental moving averages. Truth
    /// includes inverse MA companion magnitudes in `ma_moduli` and a
    /// `nonfundamental` indicator for any magnitude above one. Magnitudes
    /// within 1e−8 of unity are rejected.
    Svarma {
        /// Stationary autoregressive law and impact before the moving-average terms.
        law: VectorLaw,
        /// Theta1 through Thetaq acting on previous reduced-form shocks B e.
        ma: Vec<Vec<Vec<f64>>>,
        /// One innovation law per impact column, before the moving-average filter.
        margins: Vec<VectorInnovation>,
    },
    /// Cointegrated I(1) system in error correction form. Truth includes
    /// `equilibrium_errors` in date, relation order. No stationary level
    /// moments are reported.
    Vecm {
        /// Loading matrix alpha with variables in rows and relations in columns.
        adjustment: Vec<Vec<f64>>,
        /// Matrix beta with the same shape. Errors are beta transpose times levels.
        cointegrating: Vec<Vec<f64>>,
        /// Short-run lag matrices on first differences in ascending lag order.
        differences: Vec<Vec<Vec<f64>>>,
        /// Square nonsingular loading matrix with one column per structural innovation.
        impact: Vec<Vec<f64>>,
        /// Unrestricted constant in differences, zero if absent.
        intercept: Option<Vec<f64>>,
        /// Last response horizon in dates, with impact at zero.
        horizon: usize,
    },
    /// Output y followed by random-walk regressors. Drivers are independent
    /// regressor increments followed by a disturbance driver.
    Cointegrated {
        /// Nonempty vector of long-run regression slopes.
        beta: Vec<f64>,
        /// Correlation of the disturbance with the first increment in [-1,1].
        correlation: f64,
        /// Positive disturbance scale in units of the dependent variable.
        scale: f64,
        /// Generate an independent random walk for y instead.
        spurious: bool,
    },
    /// Panel in wide form with unit-major columns. The first driver block
    /// contains unit-major innovations. An equal-sized second block at date
    /// zero sets time-invariant unit offsets, independent of all shocks.
    /// Truth includes `unit_effects` and common `within_` population targets.
    PanelVar {
        /// Common law applied to deviations from unit offsets.
        law: VectorLaw,
        /// Positive entity count determining the number of variable blocks per row.
        units: usize,
        /// Nonnegative standard deviation of each offset.
        spread: f64,
    },
    /// Instrumented shock s, outcome y, control x and instrument z.
    /// Drivers are z, endogenous shifter v, y noise and x noise. The shock
    /// is relevance times z plus v. The outcome follows an AR(1) with
    /// coefficient 0.5, the declared shock effect and loading 0.6 on v.
    /// The control has AR coefficient 0.3 and shock loading 0.4.
    ProjectionIv {
        /// Instrument loading in the first stage, including zero for weak designs.
        relevance: f64,
        /// Immediate response of y to a unit change in the shock.
        effect: f64,
        /// Last horizon of the outcome response with persistence 0.5.
        horizon: usize,
    },
    /// Smooth transition with a common impact matrix. A final driver
    /// moves a latent AR(1) state with persistence 0.9. The logistic weight
    /// on expansion uses the current state. Truth includes `state`,
    /// `weight` and frozen `recession_` and `expansion_` population targets.
    StateDependent {
        /// Recession law and common intercept and impact.
        law: VectorLaw,
        /// Expansion lag matrices, matching the recession lag count.
        expansion: Vec<Vec<Vec<f64>>>,
        /// Positive coefficient on the current state in the expansion log odds.
        speed: f64,
    },
}
