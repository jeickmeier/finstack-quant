//! Gaussian error correction and structural shock identification.
//! Levels, unrestricted rank evidence and normalized coefficients share
//! the declared series order. Structural shock order is separate.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Position of deterministic terms in a Gaussian error-correction system.
/// The choice sets the critical values and the row count of the relation
/// basis. Cases II and IV append one deterministic row after the series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JohansenCase {
    /// I. Exclude constants and trends from both blocks.
    None,
    /// II. An intercept inside each equilibrium relation.
    RestrictedConstant,
    /// III. An unrestricted constant in each change equation.
    Constant,
    /// IV. A trend inside each relation and unrestricted equation constants.
    RestrictedTrend,
    /// V. Unrestricted equation intercepts and trends.
    Trend,
}

/// Number of cointegrating relations used for conditional estimation.
/// The tests start at zero. Rejecting every null selects full rank.
/// A fixed rank leaves both unrestricted test decisions available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum VecmRank {
    /// Use a specified rank even if sequential tests disagree.
    Fixed {
        /// Number of relations, from zero through the series count.
        rank: usize,
    },
    /// First null rank retained by the sequential five-percent trace tests.
    Trace,
    /// First null rank retained by the sequential five-percent largest-root tests.
    MaxEigen,
}

/// Gaussian system with optional joint column-space restrictions.
/// For [`crate::vecm_system()`], supply complete levels in the desired
/// series order. Each supplied basis must have at least as many independent
/// columns as the selected rank. Omit both bases at rank zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmSystemSpec {
    /// Complete equally spaced levels, oldest date first, one row per date.
    /// After trimming `lags` rows, allow at least two rows per series plus
    /// one row per lagged change column and deterministic regressor.
    pub levels: Vec<Vec<f64>>,
    /// Distinct column labels for two to twelve series, up to eleven in cases II and IV.
    pub names: Vec<String>,
    /// Positive autoregressive order in levels, one more than the number of lagged changes.
    pub lags: usize,
    /// Placement of deterministic terms for both estimation and rank tests.
    /// Only restricted terms need matching rows in `beta_basis`.
    pub case: JohansenCase,
    /// Fixed rank or a sequential rule applied before any restrictions.
    pub rank: VecmRank,
    /// One distinct series label per relation, in the order that sets the corresponding
    /// rows of beta to identity. Leave empty for automatic pivoting.
    #[serde(default)]
    pub normalization: Vec<String>,
    /// Full-column-rank basis A in alpha = A phi, one row per equation.
    /// Omit for unrestricted adjustment. A zero row imposes weak exogeneity.
    pub alpha_basis: Option<Vec<Vec<f64>>>,
    /// Full-column-rank basis H in beta = H psi, one row per series followed
    /// by the restricted deterministic term, if any. Omit for unrestricted beta.
    pub beta_basis: Option<Vec<Vec<f64>>>,
    /// Number of future dates, zero for estimation only.
    pub horizon: usize,
}

/// Sequential evidence against one null rank in an unrestricted Gaussian system.
/// A statistic must strictly exceed its own critical value to reject.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmRankTest {
    /// Null rank, in ascending order starting at zero.
    pub rank: usize,
    /// Trace likelihood ratio combining all remaining roots against full rank.
    pub trace: f64,
    /// Likelihood ratio against the next higher rank.
    pub max_eigen: f64,
    /// Five-percent upper critical value for this deterministic case and null rank.
    pub trace_critical: f64,
    /// Upper five-percent maximum eigenvalue critical value.
    pub max_eigen_critical: f64,
}

/// Likelihood ratio for homogeneous adjustment or relation restrictions.
/// The comparison holds the rank fixed at the selected value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmRestrictionTest {
    /// Twice the maximized log likelihood loss at the selected rank.
    pub statistic: f64,
    /// Number of independent exclusions used as chi-square degrees of freedom.
    pub df: usize,
    /// Upper-tail probability under the asymptotic chi-square law.
    pub p_value: f64,
}

/// Conditional predictive exclusion in an error-correction equation.
/// The test holds beta fixed, freeing adjustment coefficients even when
/// the fitted system imposes an adjustment basis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmGrangerTest {
    /// Zero-based predictor column in the input series order.
    pub cause: usize,
    /// Zero-based response equation in the input series order.
    pub response: usize,
    /// Whether the test includes exclusion of the predictor's lagged level.
    pub long_run: bool,
    /// Homoskedastic F statistic, conditional on the selected beta space.
    pub statistic: f64,
    /// Numerator degrees of freedom counting independent exclusions.
    pub df_num: usize,
    /// Degrees of freedom in the unrestricted conditional equation.
    pub df_den: usize,
    /// Upper-tail probability from the F distribution with the reported degrees of freedom.
    pub p_value: f64,
}

/// Estimation, tests and level conversion under the selected rank.
/// Compare the projector for the relation space across normalizations.
/// Only the stochastic levels enter `pi`. Contributions from restricted
/// deterministic rows move to the level intercept or trend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmSystemFit {
    /// Number of retained rows after trimming the first p dates.
    pub n_obs: usize,
    /// Retained rank used for the model.
    pub rank: usize,
    /// Unrestricted squared canonical correlations in descending order, one per series.
    pub eigenvalues: Vec<f64>,
    /// Trace and maximum eigenvalue evidence at each null rank.
    pub tests: Vec<VecmRankTest>,
    /// Number of consecutive five-percent trace rejections starting at zero.
    pub trace_rank: usize,
    /// Number of consecutive five-percent largest-root rejections starting at zero.
    pub max_eigen_rank: usize,
    /// Ordered labels of the identity rows of beta.
    pub normalization: Vec<String>,
    /// One row per response equation and one column per normalized equilibrium relation.
    pub alpha: Vec<Vec<f64>>,
    /// Relation columns by series, with any restricted deterministic row last.
    pub beta: Vec<Vec<f64>>,
    /// Orthogonal projector onto the cointegrating space including restricted terms.
    pub projection: Vec<Vec<f64>>,
    /// Product alpha beta transpose on stochastic levels, response by predictor.
    pub pi: Vec<Vec<f64>>,
    /// One row per response, then lag-major changes starting at lag one.
    pub short_run: Vec<Vec<f64>>,
    /// Level VAR coefficients by equation then lag then series, excluding deterministic terms.
    pub level_coefficients: Vec<Vec<f64>>,
    /// Equation intercepts including any contribution from a restricted constant.
    pub intercept: Vec<f64>,
    /// Trend coefficients per period, with time one at the first level observation.
    pub trend: Vec<f64>,
    /// Innovations in chronological order, one row per retained date.
    pub residuals: Vec<Vec<f64>>,
    /// Innovation cross-products divided by the retained observation count.
    pub covariance: Vec<Vec<f64>>,
    /// Joint likelihood ratio against the unrestricted model at the same rank.
    /// Absent when the supplied bases impose no independent exclusions.
    pub restrictions: Option<VecmRestrictionTest>,
    /// Tests that one adjustment row vanishes, each against the unrestricted
    /// model at the chosen rank. Empty at zero and full rank.
    pub weak_exogeneity: Vec<VecmRestrictionTest>,
    /// Conditional short-run and joint predictive exclusions, absent for empty hypotheses.
    pub granger: Vec<VecmGrangerTest>,
    /// Largest root modulus after removing the common unit roots.
    pub transitory_radius: f64,
    /// One row per future date in series order. A stable system at horizon zero
    /// returns an empty matrix. Unstable transitory dynamics leave this absent.
    pub forecasts: Option<Vec<Vec<f64>>>,
    /// Stability explanation when forecasts are withheld, absent when a path is returned.
    pub unavailable: Option<String>,
}

/// A structural zero on impact or in the long-run level response.
/// Use response indices on the data axis and shock indices on the
/// permanent-first axis of [`SvecFit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvecZero {
    /// Zero-based response row in the declared series order.
    pub equation: usize,
    /// Zero-based shock index with common trends first.
    pub shock: usize,
    /// True for a long-run zero, false for an impact zero.
    pub long_run: bool,
}

/// Identification inside the permanent and transitory shock spaces.
/// Select a recursive convention or supply simultaneous exclusions.
/// A seeded rotation may be one of several admissible solutions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SvecMethod {
    /// King–Plosser–Stock–Watson with recursive long-run trend anchors.
    Kpsw,
    /// Cholesky orthogonalization of common-trend and spread innovations.
    GonzaloNg,
    /// Seeded orthogonal rotations within the two shock blocks.
    Custom {
        /// Distinct (equation, shock, horizon) exclusions applied simultaneously.
        /// Provide at least one. Both indices are zero-based and below the series count.
        zeros: Vec<SvecZero>,
        /// Seed for selecting free rotation directions. Reuse the seed and
        /// restriction order to reproduce a partially identified solution.
        seed: u32,
    },
}

/// Structural estimation from complete levels and a rank policy.
/// [`crate::svec()`] estimates the reduced form first. Unstable transitory
/// dynamics prevent structural identification even at horizon zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvecSpec {
    /// Reduced-rank specification. The horizon also determines the last impulse response.
    pub system: VecmSystemSpec,
    /// Rule for separating shocks within each block. Custom exclusions
    /// rotate the recursive solution without mixing permanent and transitory shocks.
    pub method: SvecMethod,
}

/// Permanent and transitory structural innovations and level responses.
/// Columns before `permanent` carry common trends. Later columns can
/// move levels on impact but have zero limiting response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvecFit {
    /// Underlying reduced-form estimates and rank decision.
    pub system: VecmSystemFit,
    /// Identification rule including supplied exclusions and any seed.
    pub method: SvecMethod,
    /// Number of leading permanent columns, the series count minus rank.
    pub permanent: usize,
    /// Impact matrix by response then unit-variance structural shock.
    pub impact: Vec<Vec<f64>>,
    /// Infinite-horizon level response by variable and shock.
    pub long_run: Vec<Vec<f64>>,
    /// Historical shock recovery, contributions and reconstruction, dated from
    /// zero at the first observation after the level lag window.
    pub history: crate::ShockAccounting,
    /// Level responses from impact through the horizon by date, response and shock.
    pub responses: Vec<Vec<Vec<f64>>>,
    /// Forecast error variance fractions at horizons one through H, by
    /// horizon, response and shock.
    pub fevd: Vec<Vec<Vec<f64>>>,
}
