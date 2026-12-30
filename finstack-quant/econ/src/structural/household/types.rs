//! Inputs and diagnostics for discrete-time incomplete markets.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One liquid asset and a finite Markov income process. Quantities are real levels per person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdSpec {
    /// Strictly increasing asset nodes. The endpoints are hard borrowing and saving limits.
    pub grid: Vec<f64>,
    /// Positive endowments by state, or efficiency units with a firm.
    /// With matching, supply unemployment income and baseline match productivity in that order.
    pub income: Vec<f64>,
    /// Current-by-next state probabilities. Search uses unemployed then employed.
    pub transition: Vec<Vec<f64>>,
    /// Discount factor in (0,1).
    pub beta: f64,
    /// Positive relative risk aversion. One gives log utility.
    pub risk_aversion: f64,
    /// Net real return on inherited assets as a decimal, or initial trial within the market bracket.
    pub rate: f64,
    /// Unit mass by state and grid point, selecting an invariant mixture if needed.
    pub initial: Option<Vec<Vec<f64>>>,
    /// Endogenous returns clearing saving against bonds and optionally productive capital.
    pub market: Option<HouseholdMarket>,
    /// Endogenous job transitions and wages for a two-state process.
    pub search: Option<HouseholdSearch>,
    /// Number of adaptive midpoint insertion passes, default zero.
    #[serde(default)]
    pub refinements: usize,
    /// Number of dates for the square sequence Jacobians, zero disables them.
    #[serde(default)]
    pub horizon: usize,
    /// Unique requested partial-equilibrium inputs, in return order.
    #[serde(default)]
    pub inputs: Vec<HouseholdInput>,
    /// Additive deterministic news, revealed together before date zero. Omit for no path.
    #[serde(default)]
    pub shocks: Vec<HouseholdShock>,
    /// Central difference step for derivatives in level units, default 0.00001.
    pub step: Option<f64>,
    /// If present, use this positive amplitude for a second-order expansion along the shock path.
    pub curvature_step: Option<f64>,
}

/// Bracket for a stationary asset market, with a fixed per-capita stock of public bonds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdMarket {
    /// Fixed bond supply in goods, positive for net assets.
    pub bonds: f64,
    /// Lower bound on the net real return, strictly above -1.
    pub lower_rate: f64,
    /// Upper bound on the net real return.
    pub upper_rate: f64,
    /// Cobb–Douglas production with one unit of inelastic effective labour.
    pub firm: Option<HouseholdFirm>,
}

/// Competitive constant returns technology with unit aggregate labour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdFirm {
    /// Positive total factor productivity.
    pub productivity: f64,
    /// Capital exponent in (0,1).
    pub share: f64,
    /// Per-period capital depreciation fraction in `[0, 1]`.
    pub depreciation: f64,
}

/// Search market calibrated to the supplied baseline transition probabilities.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdSearch {
    /// Worker's Nash surplus share in (0,1).
    pub bargaining: f64,
    /// Fraction of the wage fixed at the stationary Nash norm. Zero is Nash, one is rigid.
    pub rigidity: f64,
    /// Matching technology for one unemployed worker and a variable number of vacancies.
    pub matching: HouseholdMatching,
    /// Nonnegative semi-elasticity of separation to a decline in productivity.
    #[serde(default)]
    pub separation_elasticity: f64,
}

/// Constant returns matching technologies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum HouseholdMatching {
    /// Finding probability equals efficiency times tightness to the power one minus elasticity.
    CobbDouglas {
        /// Matching efficiency, strictly positive.
        efficiency: f64,
        /// Elasticity with respect to unemployed workers, in (0,1).
        elasticity: f64,
    },
    /// Den Haan–Ramey–Watson matching with bounded finding and filling rates.
    Drw {
        /// Positive shape exponent.
        curvature: f64,
    },
}

/// Date-specific shifts relative to the stationary inputs. All fields default to zero.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HouseholdShock {
    /// Additive decimal return on current assets. Unavailable with endogenous rates.
    pub rate: f64,
    /// Common nonasset transfer in goods.
    pub transfer: f64,
    /// Pay increment per efficiency unit, or increment to employed earnings in search.
    pub wage: f64,
    /// Increment to unemployed-to-employed transition probability.
    pub finding: f64,
    /// Increment to employed-to-unemployed transition probability.
    pub separation: f64,
    /// Match productivity increment, passed through wages and hiring.
    pub productivity: f64,
}

/// An input column family for partial sequence-space derivatives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HouseholdInput {
    /// Current asset return.
    Rate,
    /// Uniform income transfer.
    Transfer,
    /// Wage per efficiency unit or employed pay.
    Wage,
    /// Job finding probability.
    Finding,
    /// Separation probability.
    Separation,
    /// Match productivity, including all hiring and wage feedback.
    Productivity,
}

/// Fake-news response matrices in levels, each row an outcome date, each column an input date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdJacobian {
    /// Additive perturbation differentiated around the stationary path.
    pub input: HouseholdInput,
    /// Aggregate consumption derivatives.
    pub consumption: Vec<Vec<f64>>,
    /// Aggregate end-of-period saving derivatives.
    pub assets: Vec<Vec<f64>>,
}

/// Job-market quantities. Separations and matches affect next period's employment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdJobs {
    /// Wage at the current match productivity.
    pub wage: f64,
    /// Value of a filled job.
    pub value: f64,
    /// Real cost per vacancy implied by baseline free entry.
    pub cost: f64,
    /// Posted vacancies per person.
    pub vacancies: f64,
    /// Unemployed population fraction before hiring.
    pub unemployment: f64,
    /// Hires per person.
    pub hires: f64,
    /// Separations per person.
    pub separations: f64,
    /// Probability of finding employment.
    pub finding: f64,
    /// Probability of filling a vacancy.
    pub filling: f64,
    /// Absolute free-entry error for active vacancies, or positive profit at a corner.
    pub entry_error: f64,
}

/// Aggregate quantities at one date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdPeriod {
    /// Net decimal rate paid on inherited assets.
    pub rate: f64,
    /// Net return on newly chosen assets, payable one period later even on the last path date.
    pub next_rate: f64,
    /// End-of-period assets.
    pub assets: f64,
    /// Current consumption.
    pub consumption: f64,
    /// Current wage or endowment multiplier.
    pub wage: f64,
    /// Newly installed capital. Zero in an endowment economy.
    pub capital: f64,
    /// End-of-period asset excess, present only in equilibrium mode.
    pub clearing_error: Option<f64>,
    /// Current mass by employment or income state.
    pub state_mass: Vec<f64>,
    /// Search outcomes when enabled.
    pub jobs: Option<HouseholdJobs>,
    /// Absolute error in the aggregate household budget.
    pub resource_error: f64,
}

/// Local directional expansion in multiples of the supplied sequence of news.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdExpansion {
    /// First derivative of consumption with respect to path scale.
    pub consumption_linear: Vec<f64>,
    /// Half the second derivative of consumption.
    pub consumption_quadratic: Vec<f64>,
    /// First derivative of end-of-period assets.
    pub assets_linear: Vec<f64>,
    /// Half the second derivative of end-of-period assets.
    pub assets_quadratic: Vec<f64>,
}

/// One stationary solution before or after midpoint refinement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdGrid {
    /// Asset nodes per income state.
    pub nodes: usize,
    /// Aggregate asset holdings.
    pub assets: f64,
    /// Aggregate consumption.
    pub consumption: f64,
    /// Maximum relative Euler inequality violation at nodes.
    pub euler_error: f64,
    /// Maximum relative Euler inequality violation at interval midpoints.
    pub midpoint_error: f64,
    /// Population at the upper asset bound.
    pub upper_mass: f64,
    /// Population at the borrowing constraint.
    pub lower_mass: f64,
    /// Absolute error in stationary aggregate resources.
    pub resource_error: f64,
}

/// Household policies are indexed first by income and then by increasing assets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdFit {
    /// Final asset grid.
    pub grid: Vec<f64>,
    /// Current-to-next income probabilities at stationarity.
    pub transition: Vec<Vec<f64>>,
    /// Stationary asset choices.
    pub savings: Vec<Vec<f64>>,
    /// Stationary consumption policy.
    pub consumption_policy: Vec<Vec<f64>>,
    /// Invariant probability mass by income and asset node.
    pub distribution: Vec<Vec<f64>>,
    /// Invariant probability mass by income state.
    pub state_mass: Vec<f64>,
    /// Net decimal real return.
    pub rate: f64,
    /// Aggregate end-of-period assets.
    pub assets: f64,
    /// Aggregate consumption.
    pub consumption: f64,
    /// Real wage or income multiplier.
    pub wage: f64,
    /// Capital in a production economy, otherwise zero.
    pub capital: f64,
    /// Signed stationary asset-market residual if clearing was requested.
    pub clearing_error: Option<f64>,
    /// Labour market outcomes if search was requested.
    pub jobs: Option<HouseholdJobs>,
    /// Supremum consumption-policy update at convergence.
    pub policy_error: f64,
    /// L1 distance from one undamped histogram step.
    pub distribution_error: f64,
    /// Absolute deviation of total probability from one.
    pub mass_error: f64,
    /// Number of endogenous-grid iterations on the final grid at the reported rate.
    pub policy_iterations: usize,
    /// Histogram iterations on the final grid at the reported rate.
    pub distribution_iterations: usize,
    /// Ordered refinement history including the initial grid.
    pub refinement: Vec<HouseholdGrid>,
    /// Partial household derivatives in requested order.
    pub jacobians: Vec<HouseholdJacobian>,
    /// Perfect-foresight transition from the stationary distribution.
    pub path: Vec<HouseholdPeriod>,
    /// Optional second-order directional expansion.
    pub expansion: Option<HouseholdExpansion>,
}
