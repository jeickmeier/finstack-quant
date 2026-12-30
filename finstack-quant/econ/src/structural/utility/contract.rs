//! Parameters and outputs of the recursive endowment economy.
//!
//! [`crate::UtilitySpec`] uses a single model period for preference and process
//! inputs. Inspect [`crate::UtilityFit`] for both real and nominal prices and their
//! maturity profiles.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// AR(1) volatility index h. The standard deviations of both growth shocks
/// are multiplied by exp(tanh(h)), retaining finite Gaussian growth moments.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilityVolatility {
    /// One-period autoregressive coefficient of h, strictly between −1 and 1.
    pub persistence: f64,
    /// Positive per-period standard deviation of the independent index innovation.
    pub innovation: f64,
    /// Odd number of evenly spaced volatility nodes, at least three.
    pub points: usize,
}

/// Epstein–Zin endowment model with log quantities and independent standard normals.
///
/// Let s = exp(tanh(h)). Next log consumption growth is mean_growth + x +
/// s × growth_volatility × z, and next x is persistence × x +
/// s × news_volatility × e. Inflation is next log price growth. It loads
/// on today's x and the same z and e plus an independent innovation.
/// All growth, volatility and inflation parameters are in per-period decimal
/// units. Annualization changes the yield scale only. [`crate::recursive_utility()`]
/// evaluates the limiting cases of unit risk aversion and unit elasticity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilitySpec {
    /// Subjective discount factor per period, strictly between zero and one.
    pub discount: f64,
    /// Positive relative risk aversion. One gives geometric certainty equivalents.
    pub risk_aversion: f64,
    /// Positive elasticity of intertemporal substitution. One gives a log time aggregator.
    pub elasticity: f64,
    /// Mean log consumption growth per period when x is zero.
    pub mean_growth: f64,
    /// Nonnegative baseline standard deviation of transitory log consumption growth.
    pub growth_volatility: f64,
    /// Persistence of expected growth deviation x, strictly between −1 and 1.
    pub persistence: f64,
    /// Nonnegative baseline innovation standard deviation of x.
    pub news_volatility: f64,
    /// Odd number of x nodes, at least three with news and exactly one without.
    pub growth_points: usize,
    /// Optional persistent volatility process. Omit for constant standard deviations.
    pub volatility: Option<UtilityVolatility>,
    /// Mean log price growth per period at x = 0.
    pub inflation: f64,
    /// Signed change in conditional mean log inflation per unit of the current
    /// expected log growth deviation.
    pub inflation_loading: f64,
    /// Signed change in log inflation per standard normal transitory growth
    /// innovation, before scaling the consumption innovation.
    pub inflation_growth: f64,
    /// Signed change in log inflation per standard normal news innovation shared with
    /// next period's expected growth.
    pub inflation_news: f64,
    /// Nonnegative standard deviation of independent log inflation shocks.
    pub inflation_volatility: f64,
    /// Standard-normal Gauss–Hermite order per shock, one of 5, 7, 10, 15, 20.
    pub quadrature: usize,
    /// Positive maximum maturity in model periods, including all shorter maturities.
    pub periods: usize,
    /// Positive number of model periods per year for annual continuously compounded
    /// yields. For example, use four for quarterly inputs.
    pub annualization: usize,
    /// Exponent on gross consumption growth in the one-period real equity payoff.
    pub leverage: f64,
    /// Positive absolute tolerance on the maximum log utility recursion residual.
    pub tolerance: f64,
    /// Positive maximum number of value updates before reporting nonconvergence.
    pub max_iterations: usize,
}

/// Unit zero-coupon claims at x = h = 0 with future shocks still priced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilityCurve {
    /// Prices today in units of the payoff currency for maturities 1 through periods.
    pub prices: Vec<f64>,
    /// Continuously compounded annual decimal yields in increasing maturity order.
    pub yields: Vec<f64>,
    /// Annualized physical expected average of the future one-period log rates.
    pub expected_rates: Vec<f64>,
    /// Yield less expected average short rate, in annual decimal units.
    pub term_premia: Vec<f64>,
}

/// A Gaussian quadrature outcome at the risky steady state, before weighting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilityKernel {
    /// Standard normal draw moving the next period's expected growth state.
    pub news: f64,
    /// Standard-normal log volatility innovation, zero for constant volatility.
    pub volatility: f64,
    /// Standard-normal innovation to realized consumption growth.
    pub growth: f64,
    /// Independent standard normal inflation draw before scaling by inflation
    /// volatility.
    pub inflation: f64,
    /// Joint physical probability of the four nodes.
    pub weight: f64,
    /// Real discount factor for a one-period consumption payoff at this quadrature
    /// outcome.
    pub real: f64,
    /// Real discount factor divided by gross inflation.
    pub nominal: f64,
}

/// Conditional one-period moments at the risky steady state, without annualization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilityMoments {
    /// Conditional mean of the one-period real discount factor under physical
    /// probabilities.
    pub sdf_mean: f64,
    /// Population standard deviation of the real stochastic discount factor.
    pub sdf_std: f64,
    /// Standard deviation of the real discount factor divided by its mean.
    pub hansen_jagannathan_bound: f64,
    /// Simple real risk-free rate in decimal units.
    pub risk_free: f64,
    /// Price of gross consumption growth raised to leverage.
    pub equity_price: f64,
    /// Expected simple real return on that one-period claim.
    pub equity_return: f64,
    /// Expected simple return less the real risk-free rate.
    pub equity_premium: f64,
    /// Population standard deviation of the simple equity return.
    pub equity_std: f64,
    /// One-period equity premium divided by its standard deviation, absent at zero risk.
    pub sharpe_ratio: Option<f64>,
}

/// Infinite-horizon solution in units of current consumption.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UtilityFit {
    /// Increasing grid of expected growth deviations x.
    pub growth_grid: Vec<f64>,
    /// Increasing grid of volatility indices h.
    pub volatility_grid: Vec<f64>,
    /// Normalized continuation values V/C, flattened with x varying fastest.
    pub values: Vec<f64>,
    /// Certainty equivalents of next V divided by current C, in the same state order.
    pub certainty_equivalents: Vec<f64>,
    /// Steady-state V/C when all future shocks are disabled.
    pub deterministic_value: f64,
    /// V/C at x = h = 0 when agents price future uncertainty.
    pub risky_value: f64,
    /// Joint quadrature outcomes at x = h = 0, inflation varying fastest.
    pub kernel: Vec<UtilityKernel>,
    /// One-period conditional asset moments at the risky steady state.
    pub moments: UtilityMoments,
    /// Claims paying one unit of consumption at maturity.
    pub real: UtilityCurve,
    /// Claims paying one unit of currency at maturity.
    pub nominal: UtilityCurve,
    /// Number of simultaneous log value updates completed.
    pub iterations: usize,
    /// Maximum absolute log utility fixed-point discrepancy on the grid.
    pub residual: f64,
    /// Maximum absolute relative bond recursion error over both grids and all maturities.
    pub pricing_residual: f64,
}
