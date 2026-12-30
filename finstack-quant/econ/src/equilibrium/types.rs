use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Position of deterministic terms in a Gaussian error-correction system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JohansenCase {
    /// I. No deterministic terms.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmSystemSpec {
    /// Complete equally spaced levels, oldest date first, one row per date.
    pub levels: Vec<Vec<f64>>,
    /// Distinct column labels for two to twelve series, up to eleven in cases II and IV.
    pub names: Vec<String>,
    /// Positive autoregressive order in levels, one more than the number of lagged changes.
    pub lags: usize,
    /// Deterministic terms and critical value family.
    pub case: JohansenCase,
    /// Fixed rank or a sequential rule applied before any restrictions.
    pub rank: VecmRank,
    /// Ordered labels of the rows of beta to set to identity, empty for automatic pivoting.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmRankTest {
    /// Null rank, in ascending order starting at zero.
    pub rank: usize,
    /// Likelihood ratio against full rank.
    pub trace: f64,
    /// Likelihood ratio against the next higher rank.
    pub max_eigen: f64,
    /// Upper five-percent trace critical value.
    pub trace_critical: f64,
    /// Upper five-percent maximum eigenvalue critical value.
    pub max_eigen_critical: f64,
}

/// Likelihood ratio for homogeneous adjustment or relation restrictions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmRestrictionTest {
    /// Twice the maximized log likelihood loss at the selected rank.
    pub statistic: f64,
    /// Number of independent excluded parameters.
    pub df: usize,
    /// Upper-tail probability under the asymptotic chi-square law.
    pub p_value: f64,
}

/// Conditional predictive exclusion in an error-correction equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmGrangerTest {
    /// Zero-based predictor index.
    pub cause: usize,
    /// Zero-based response equation index.
    pub response: usize,
    /// Whether the test includes exclusion of the predictor's lagged level.
    pub long_run: bool,
    /// Homoskedastic F statistic, conditional on the selected beta space.
    pub statistic: f64,
    /// Number of independent exclusions.
    pub df_num: usize,
    /// Degrees of freedom in the unrestricted conditional equation.
    pub df_den: usize,
    /// Upper-tail F reference probability.
    pub p_value: f64,
}

/// Estimation, tests and level conversion under the selected rank.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmSystemFit {
    /// Number of retained rows after trimming the first p dates.
    pub n_obs: usize,
    /// Retained rank used for the model.
    pub rank: usize,
    /// Descending unrestricted squared canonical correlations.
    pub eigenvalues: Vec<f64>,
    /// Trace and maximum eigenvalue evidence at each null rank.
    pub tests: Vec<VecmRankTest>,
    /// Sequential five-percent trace decision.
    pub trace_rank: usize,
    /// Sequential five-percent maximum eigenvalue decision.
    pub max_eigen_rank: usize,
    /// Ordered labels of the identity rows of beta.
    pub normalization: Vec<String>,
    /// Adjustment columns by response equation.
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
    pub restrictions: Option<VecmRestrictionTest>,
    /// Tests that one adjustment row vanishes, each against the unrestricted
    /// model at the chosen rank. Empty at zero and full rank.
    pub weak_exogeneity: Vec<VecmRestrictionTest>,
    /// Conditional short-run and joint predictive exclusions, absent for empty hypotheses.
    pub granger: Vec<VecmGrangerTest>,
    /// Largest root modulus after removing the common unit roots.
    pub transitory_radius: f64,
    /// Forecast levels by future date from the converted level system, absent if unstable.
    pub forecasts: Option<Vec<Vec<f64>>>,
    /// Reason forecasts could not be produced.
    pub unavailable: Option<String>,
}

/// A structural zero on impact or in the long-run level response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvecZero {
    /// Zero-based response index.
    pub equation: usize,
    /// Zero-based shock index with common trends first.
    pub shock: usize,
    /// True for a long-run zero, false for an impact zero.
    pub long_run: bool,
}

/// Identification inside the permanent and transitory shock spaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SvecMethod {
    /// King–Plosser–Stock–Watson with recursive long-run trend anchors.
    Kpsw,
    /// Cholesky orthogonalization of common-trend and spread innovations.
    GonzaloNg,
    /// Seeded orthogonal rotations within the two shock blocks.
    Custom {
        /// Nonempty list of simultaneous short-run and long-run exclusions.
        zeros: Vec<SvecZero>,
        /// Unsigned seed for drawing otherwise unidentified directions.
        seed: u32,
    },
}

/// Structural estimation from complete levels and a rank policy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvecSpec {
    /// Reduced-rank specification. The horizon also determines the last impulse response.
    pub system: VecmSystemSpec,
    /// Structural identification rule inside the shock spaces.
    pub method: SvecMethod,
}

/// Permanent and transitory structural innovations and level responses.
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
