//! Strategy-level capital allocation schemes with exact capital apportionment.

mod engine;
mod limits;

pub use engine::{
    AllocationCovarianceProvenance, AllocationDiagnostics, AllocationSampleProvenance,
    AllocationSampleSummary, AllocationScheme, CAPITAL_ROUNDING_RULE, MAX_CAPITAL_DECIMAL_PLACES,
    MAX_RISK_BUDGET_SWEEPS, RiskBudgetControls, RiskBudgetDiagnostics, StrategyAllocation,
    StrategyAllocationInput, WeightAllocationResult, WeightAllocationSpec, allocate_weights,
};
