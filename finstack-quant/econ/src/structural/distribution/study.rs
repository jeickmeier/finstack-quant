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
/// * `spec` - A bounded density target, a fixed-grid household with a transfer
///   impulse, a production economy with separate training and audit paths, or
///   a supplied log-linear capital law and held-out capital levels.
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
