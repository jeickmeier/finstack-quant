//! Infinite-horizon homothetic recursion in consumption units.
//!
//! [`crate::recursive_utility()`] first solves continuation utility on the state grid,
//! then evaluates asset prices and conditional return moments under the same
//! innovation law.

use super::{
    contract::{UtilityFit, UtilitySpec},
    grid::{Grid, log_mean, positive_exp},
    pricing::{curves, kernel, moments},
};
use crate::ensure_finite_computation;
use finstack_quant_core::{
    Error, Result,
    math::elementary::{expm1, log, log1p},
};

fn check_stationarity(discount: f64, power: f64, growth: f64) -> Result<()> {
    if !growth.is_finite() || log(discount) + power * growth >= 0.0 {
        return Err(Error::Validation(
            "Singular or divergent recursive utility growth path".into(),
        ));
    }
    Ok(())
}

// With constant log certainty-equivalent growth m the normalized solution
// satisfies (V/C)^a = (1-beta)/(1-beta exp(a*m)). Use its log limit at a=0.
fn stationary(discount: f64, power: f64, growth: f64) -> Result<f64> {
    check_stationarity(discount, power, growth)?;
    let odds = discount / (1.0 - discount);
    let value = if power == 0.0 {
        odds * growth
    } else {
        -log1p(-odds * expm1(power * growth)) / power
    };
    ensure_finite_computation(value, "Nonfinite stationary utility")
}

/// Solve normalized Epstein–Zin utility and price unit zero-coupon bonds.
///
/// Growth news and the volatility index follow stationary autoregressions.
/// The deterministic solution disables all risk. The risky steady state sets
/// current deviations to zero and retains the conditional distribution of
/// future shocks. The state grid encloses every quadrature transition.
/// Bilinear interpolation acts on log utility and log bond prices.
///
/// # Arguments
///
/// * `spec` - [`crate::UtilitySpec`]. Supply positive risk aversion and elasticity,
///   allowing their unit limits, and a discount factor strictly between zero and one.
///   Express growth and inflation as decimal log changes per period. Use a single
///   expected-growth node without news or an odd grid of at least three nodes with news.
///   Optional persistent volatility scales both consumption shocks. Choose quadrature
///   order per innovation, a positive maximum bond maturity in model periods and a
///   positive number of periods per year for yield quotes.
///
/// # Returns
///
/// A [`crate::UtilityFit`] with grid continuation values, quadrature outcomes and
/// one-period moments at the risky steady state. Both curves run from one period
/// through the requested maturity and quote annualized log yields.
///
/// # Errors
///
/// Rejects nonstationary or invalid parameters, excessive work or storage,
/// divergent or nonconvergent recursions and unrepresentable values or prices.
///
/// # References
///
/// - Epstein and Zin (1989), [Substitution, Risk Aversion, and the Temporal Behavior
///   of Consumption and Asset Returns: A Theoretical
///   Framework](https://people.bu.edu/lepstein/files-research/EZ1989.pdf). Recursive
///   preferences separate risk aversion from intertemporal substitution.
/// - Backus, Routledge and Zin (2009 draft), [The cyclical component of US asset
///   returns](https://pages.stern.nyu.edu/~dbackus/GE_asset_pricing/Zin_lausanne/BRZ_returns_latest.pdf).
///   Section 4 motivates consumption normalization and the real pricing kernel.
///
/// # Examples
///
/// Price one- and two-period claims with constant consumption and no inflation risk.
/// With no growth news the grid has only one growth state.
///
/// ```
/// use finstack_quant_econ::{UtilitySpec, recursive_utility};
///
/// let fit = recursive_utility(&UtilitySpec {
///     discount: 0.98, risk_aversion: 2.0, elasticity: 1.5,
///     mean_growth: 0.0, growth_volatility: 0.0, persistence: 0.0,
///     news_volatility: 0.0, growth_points: 1, volatility: None,
///     inflation: 0.0, inflation_loading: 0.0, inflation_growth: 0.0,
///     inflation_news: 0.0, inflation_volatility: 0.0,
///     quadrature: 5, periods: 2, annualization: 1, leverage: 1.0,
///     tolerance: 1e-12, max_iterations: 2000,
/// })?;
/// assert_eq!(fit.real.prices.len(), 2);
/// assert_eq!(fit.nominal.yields.len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn recursive_utility(spec: &UtilitySpec) -> Result<UtilityFit> {
    let grid = Grid::new(spec)?;
    let power = 1.0 - spec.elasticity.recip();
    let beta = spec.discount;
    let deterministic = stationary(beta, power, spec.mean_growth)?;
    let n = grid.states.len();
    let initial = if n == 1 {
        // For iid Gaussian growth, finite quadrature can understate tail risk
        // enough to admit a spurious fixed point. Check the exact log certainty
        // equivalent first, then solve on the same nodes used to price claims.
        let sigma = spec.growth_volatility;
        let exact_growth = spec.mean_growth + 0.5 * (1.0 - spec.risk_aversion) * sigma * sigma;
        check_stationarity(beta, power, exact_growth)?;
        stationary(beta, power, spec.mean_growth + grid.states[0].transitory)?
    } else {
        deterministic
    };
    let mut values = vec![initial; n];
    let mut updated = vec![0.0; n];
    let mut equivalents = vec![0.0; n];
    for iterations in 0..=spec.max_iterations {
        let mut residual = 0.0_f64;
        for (i, state) in grid.states.iter().enumerate() {
            // Transitory consumption is independent of the two persistent
            // innovations, so the conditional log power means add.
            let future = log_mean(
                state
                    .edges
                    .iter()
                    .map(|e| (e.weight, e.interpolate(&values))),
                1.0 - spec.risk_aversion,
            )?;
            equivalents[i] = state.growth + state.transitory + future;
            updated[i] = log_mean(
                [(1.0 - beta, 0.0), (beta, equivalents[i])].into_iter(),
                power,
            )?;
            residual = residual.max((updated[i] - values[i]).abs());
        }
        if residual <= spec.tolerance {
            let (real, nominal, pricing_residual) = curves(spec, &grid, &values, &equivalents)?;
            if pricing_residual > spec.tolerance.max(128.0 * f64::EPSILON) {
                return Err(Error::Computation(
                    "Recursive utility bond prices failed the relative pricing residual check"
                        .into(),
                ));
            }
            let kernel = kernel(spec, &grid, &values, &equivalents)?;
            let moments = moments(spec, &kernel)?;
            return Ok(UtilityFit {
                deterministic_value: positive_exp(deterministic)?,
                risky_value: positive_exp(values[n / 2])?,
                values: values
                    .into_iter()
                    .map(positive_exp)
                    .collect::<Result<_>>()?,
                certainty_equivalents: equivalents
                    .into_iter()
                    .map(positive_exp)
                    .collect::<Result<_>>()?,
                growth_grid: grid.x,
                volatility_grid: grid.h,
                real,
                nominal,
                kernel,
                moments,
                iterations,
                residual,
                pricing_residual,
            });
        }
        std::mem::swap(&mut values, &mut updated);
    }
    Err(Error::Computation("Recursive utility iteration exhausted its budget without satisfying the fixed-point residual".into()))
}
