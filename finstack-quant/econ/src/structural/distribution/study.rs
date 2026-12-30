//! Dispatch distribution studies and enforce the stationary household baseline.
//!
//! Scenario paths belong to the selected study. Keeping them out of the
//! household baseline preserves a common grid and initial mass across dates.

use super::{AggregateLawFit, AggregateLawSpec, density, forecast, projection};
use crate::{HouseholdFit, HouseholdSpec, household, structural::household::economy::Model};
use finstack_quant_core::{Error, Result};

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Aggregate law: {reason}"))
}

pub(super) fn failed(reason: &str) -> Error {
    Error::Computation(format!("Aggregate law: {reason}"))
}

pub(super) fn baseline(s: &HouseholdSpec) -> Result<(Model<'_>, HouseholdFit)> {
    if s.refinements != 0
        || s.search.is_some()
        || s.horizon != 0
        || !s.shocks.is_empty()
        || s.market.as_ref().is_some_and(|m| m.firm.is_none())
    {
        return Err(invalid(
            "use a stationary fixed-grid endowment or production household without search",
        ));
    }
    Ok((Model::new(s)?, household(s)?))
}

/// Compress a wealth distribution, estimate its dynamics or audit a capital forecast.
///
/// # Arguments
///
/// * `spec` - Choose a [`crate::AggregateLawSpec`] variant by study.
///   `Density` takes a bounded asset interval and two to six moments starting
///   with the mean and variance. `Reiter` perturbs a stationary household with
///   a one-date transfer in goods per household. `KrusellSmith` requires a
///   production household and separate training and audit paths of zero-based
///   regime indices. Both household methods require a fixed grid and zero
///   baseline horizon. `DenHaan` instead scores a supplied log-capital law
///   on positive reference levels paired with log productivity deviations.
///
/// # Returns
///
/// A matching [`crate::AggregateLawFit`] variant. Density reports quadrature
/// masses, Reiter returns date-by-cell deviations, Krusell–Smith returns a
/// fitted law with a separate audit, and Den Haan scores a supplied law.
/// Both audits use the previous forecast as the next starting level.
///
/// # Errors
///
/// Rejects infeasible moments, unsuitable stationary households, unresolved
/// projection rank, invalid regime paths, misaligned forecast axes or
/// nonpositive capital. Also fails on nonconvergence, mass loss, numerical
/// failures and work or memory limits. See [`crate::AggregateLawSpec`] for
/// the fixed-grid settings and variant-specific requirements.
///
/// # Examples
///
/// Audit a supplied law on two dates. Reference levels score the path
/// without resetting it between forecasts.
///
/// ```
/// use finstack_quant_econ::{aggregate_law, AggregateLawFit, AggregateLawSpec};
///
/// let result = aggregate_law(&AggregateLawSpec::DenHaan {
///     initial: 2.0,
///     reference: vec![4.0, 2.0],
///     productivity: vec![0.0, 0.0],
///     coefficients: [0.0, 1.0, 1.0],
/// })?;
/// assert!(matches!(result, AggregateLawFit::DenHaan(audit)
///     if audit.forecast.len() == 2 && audit.errors.len() == 2));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// Fit a bounded density from a mean, variance and third central moment without a household model.
///
/// ```
/// use finstack_quant_econ::{aggregate_law, AggregateLawFit, AggregateLawSpec};
///
/// let result = aggregate_law(&AggregateLawSpec::Density {
///     bounds: [-2.0, 2.0],
///     moments: vec![0.0, 0.7737413035499233, 0.0],
///     segments: 16,
/// })?;
/// assert!(matches!(result, AggregateLawFit::Density(density)
///     if density.recovered.len() == 3 && density.nodes.len() == density.probabilities.len()));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Winberry (2018), [A method for solving and estimating heterogeneous agent
///   macro models](https://doi.org/10.3982/QE740). Density fitting here uses
///   standardized powers on a bounded single-asset grid.
/// - Reiter (2009), [Solving heterogeneous-agent models by projection and
///   perturbation](https://doi.org/10.1016/j.jedc.2008.08.010). The retained
///   histogram modes preserve total probability to first order.
/// - Krusell and Smith (1998), [Income and Wealth Heterogeneity in the
///   Macroeconomy](https://doi.org/10.1086/250034). The forecast regression
///   here uses one log-capital slope and a log-productivity term.
/// - Den Haan (2010), [Assessing the accuracy of the aggregate law of motion
///   in models with heterogeneous agents](https://doi.org/10.1016/j.jedc.2008.12.009).
///   The recursive audit reports absolute log errors multiplied by 100.
pub fn aggregate_law(spec: &AggregateLawSpec) -> Result<AggregateLawFit> {
    use AggregateLawSpec::*;
    match spec {
        Density {
            bounds,
            moments,
            segments,
        } => density::fit(*bounds, moments, *segments).map(AggregateLawFit::Density),
        Reiter {
            household,
            rank,
            horizon,
            transfer,
            moments,
        } => projection::solve(household, *rank, *horizon, *transfer, *moments),
        KrusellSmith { .. } => forecast::solve(spec),
        DenHaan {
            initial,
            reference,
            productivity,
            coefficients,
        } => forecast::audit(*initial, reference, productivity, *coefficients)
            .map(AggregateLawFit::DenHaan),
    }
}
