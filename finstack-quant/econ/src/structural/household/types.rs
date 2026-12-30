//! Inputs and diagnostics for discrete-time incomplete markets.
//!
//! [`crate::HouseholdSpec`] describes stationary income risk and optional experiments.
//! In [`crate::HouseholdFit`], distinguish the stationary policy on the asset grid
//! from date-indexed aggregate responses.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One liquid asset and a finite Markov income process. Quantities are real levels per person.
///
/// [`crate::household()`] starts with a stationary solve. Set `inputs` and a positive
/// `horizon` for date-by-date partial derivatives. A sequence of `shocks` instead
/// specifies an anticipated path in the original units of each input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdSpec {
    /// At least two strictly increasing asset levels in goods. The first node fixes
    /// the borrowing limit and the last the saving ceiling.
    pub grid: Vec<f64>,
    /// Positive endowments by state, or efficiency units with a firm.
    /// With matching, supply unemployment income and baseline match productivity in that order.
    pub income: Vec<f64>,
    /// Square probability matrix with current states in rows and next states in
    /// columns. Rows sum to one. Search uses unemployed then employed and requires
    /// both off-diagonal probabilities strictly between zero and one.
    pub transition: Vec<Vec<f64>>,
    /// One-period utility discount factor strictly between zero and one.
    pub beta: f64,
    /// Positive relative risk aversion. One gives log utility.
    pub risk_aversion: f64,
    /// Net decimal real return on inherited assets, strictly above −1. With market
    /// clearing this is the trial rate and must lie in the supplied closed bracket.
    pub rate: f64,
    /// Initial probabilities by income row and original asset node column, summing to
    /// one across the entire grid. Supply to select a mixture when several invariant
    /// classes exist.
    pub initial: Option<Vec<Vec<f64>>>,
    /// Endogenous returns clearing saving against bonds and optionally productive
    /// capital. Omit to hold the baseline rate fixed.
    pub market: Option<HouseholdMarket>,
    /// Endogenous job transitions and wages for two states. Omit for an exogenous
    /// income process.
    pub search: Option<HouseholdSearch>,
    /// Number of adaptive midpoint insertion passes, from zero through twelve. Omit to
    /// retain the input grid.
    #[serde(default)]
    pub refinements: usize,
    /// Number of dates for the square sequence Jacobians, zero disables them.
    #[serde(default)]
    pub horizon: usize,
    /// Distinct partial-equilibrium inputs in return order. Use a nonempty list
    /// exactly when `horizon` is positive.
    #[serde(default)]
    pub inputs: Vec<HouseholdInput>,
    /// Additive deterministic news, revealed together before date zero. Omit for no path.
    #[serde(default)]
    pub shocks: Vec<HouseholdShock>,
    /// Central difference step in input level units, at least 1e-9. Defaults to 1e-5.
    pub step: Option<f64>,
    /// Amplitude of at least 1e-6 for a second-order expansion along a nonempty shock
    /// path. Omit to skip the directional expansion.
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
    /// Upper net decimal return, strictly above the lower bound. The bracket must
    /// contain a market-clearing rate.
    pub upper_rate: f64,
    /// Cobb–Douglas production with one unit of inelastic effective labour. Without a
    /// firm, bonds alone absorb household saving.
    pub firm: Option<HouseholdFirm>,
}

/// Competitive constant returns technology with unit aggregate labour. The stationary
/// mean efficiency must equal one. The lower rate plus depreciation must be positive.
/// This option excludes search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdFirm {
    /// Positive output multiplier at unit capital and effective labour.
    pub productivity: f64,
    /// Output elasticity with respect to capital, strictly between zero and one.
    pub share: f64,
    /// Per-period capital depreciation fraction in `[0, 1]`.
    pub depreciation: f64,
}

/// Search market calibrated to the two baseline transition probabilities. Match
/// productivity must exceed unemployment income. Search determines pay and job flows,
/// so omit direct wage, finding and separation shocks.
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
        /// Positive multiplier on the Cobb–Douglas flow of new matches.
        efficiency: f64,
        /// Elasticity with respect to unemployed workers, in (0,1).
        elasticity: f64,
    },
    /// Den Haan–Ramey–Watson matching with bounded finding and filling rates.
    Drw {
        /// Positive curvature parameter controlling how quickly matching rates
        /// approach their bounds.
        curvature: f64,
    },
}

/// Date-specific shifts relative to the stationary inputs. All fields default to zero.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HouseholdShock {
    /// Additive decimal return on current assets. Unavailable with endogenous rates.
    pub rate: f64,
    /// Additive transfer in goods to each household regardless of income or wealth.
    pub transfer: f64,
    /// Increment to the multiplier on endowments or efficiency units. Leave zero
    /// under search, where the model determines wages.
    pub wage: f64,
    /// Additive probability change from unemployment to employment for the next
    /// period. Requires two states with neither a firm nor search.
    pub finding: f64,
    /// Additive probability change from employment to unemployment for the next
    /// period. Requires two states with neither a firm nor search.
    pub separation: f64,
    /// Match productivity increment passed through wages and hiring. Use only
    /// with a search market.
    pub productivity: f64,
}

/// An input column family for partial sequence-space derivatives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HouseholdInput {
    /// Net decimal return on assets inherited at the input date.
    Rate,
    /// Transfer in goods to all households at the input date.
    Transfer,
    /// Wage per efficiency unit or employed pay.
    Wage,
    /// One-period finding probability from unemployed to employed. Requires
    /// exactly two income states.
    Finding,
    /// Probability of losing a job before the next period. Requires exactly two
    /// income states.
    Separation,
    /// Match productivity in a search market, including hiring and wage feedback.
    Productivity,
}

/// Fake-news response matrices in levels, each row an outcome date, each column an input date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdJacobian {
    /// Additive perturbation differentiated around the stationary path.
    pub input: HouseholdInput,
    /// Consumption per person per unit input, by response date then input date.
    pub consumption: Vec<Vec<f64>>,
    /// End-of-period assets per person per unit input, by response date then input
    /// date.
    pub assets: Vec<Vec<f64>>,
}

/// Job-market quantities. Separations and matches affect next period's employment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdJobs {
    /// Wage at the current match productivity.
    pub wage: f64,
    /// Employer continuation value of a filled job in goods.
    pub value: f64,
    /// Real cost per vacancy implied by baseline free entry.
    pub cost: f64,
    /// Number of vacancies posted per member of the entire population.
    pub vacancies: f64,
    /// Share of the population available for matching before current hires.
    pub unemployment: f64,
    /// New matches per person entering employment next period.
    pub hires: f64,
    /// Jobs lost per person before the next period.
    pub separations: f64,
    /// One-period job finding probability conditional on current unemployment.
    pub finding: f64,
    /// One-period probability that a posted vacancy results in a match.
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
    /// Average asset position chosen at this date for the next period.
    pub assets: f64,
    /// Mean real household consumption over the current period.
    pub consumption: f64,
    /// Real pay per unit of efficiency or multiplier applied to endowments.
    pub wage: f64,
    /// Newly installed capital. Zero in an endowment economy.
    pub capital: f64,
    /// End-of-period asset excess, present only in equilibrium mode.
    pub clearing_error: Option<f64>,
    /// Current mass by employment or income state.
    pub state_mass: Vec<f64>,
    /// Current labor market flows and matching probabilities, absent without search.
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
    /// First derivative of end-of-period assets by date with respect to path scale.
    pub assets_linear: Vec<f64>,
    /// Half the second derivative of end-of-period assets.
    pub assets_quadratic: Vec<f64>,
}

/// One stationary solution before or after midpoint refinement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdGrid {
    /// Number of nodes on the common asset grid at this refinement.
    pub nodes: usize,
    /// Average savings in goods under this grid's invariant distribution.
    pub assets: f64,
    /// Mean real consumption per person under the invariant distribution.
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
///
/// Use `refinement` to compare node and midpoint Euler errors across grids. The
/// distribution and policy arrays use the last grid. Sequence derivatives are partial
/// responses, whereas the transition can also include asset-market clearing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdFit {
    /// Increasing liquid asset nodes after all requested refinement passes.
    pub grid: Vec<f64>,
    /// Stationary transition matrix with current income states in rows and next states
    /// in columns.
    pub transition: Vec<Vec<f64>>,
    /// End-of-period asset choices by current income and inherited asset node.
    pub savings: Vec<Vec<f64>>,
    /// Consumption in goods by current income and inherited asset node.
    pub consumption_policy: Vec<Vec<f64>>,
    /// Invariant probability mass by income and asset node.
    pub distribution: Vec<Vec<f64>>,
    /// Invariant probability mass by income state.
    pub state_mass: Vec<f64>,
    /// Per-period net real return, at the clearing rate when a market was supplied.
    pub rate: f64,
    /// Average end-of-period household wealth in units of the consumption good.
    pub assets: f64,
    /// Mean real consumption per person under the invariant distribution.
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
    /// Directional coefficients by path date, absent without a requested curvature
    /// step.
    pub expansion: Option<HouseholdExpansion>,
}
