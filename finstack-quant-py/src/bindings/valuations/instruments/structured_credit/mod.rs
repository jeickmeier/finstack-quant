//! Typed structured-credit deal-modeling surface: `RepLine`, `PoolAsset`,
//! `AssetPool`, `Tranche`, `TrancheStructure`, the `StructuredCredit`
//! instrument and its typed companions (`CallAssumption`, `CoverageRules`,
//! `HedgeSwap`, `Waterfall`) and results (`TrancheCashflows`,
//! `EquityMetrics`, `PoolReport`, `PoolStats`, `SimulationDiagnostics`,
//! `StochasticPricingResult`).
//!
//! Mirrors the `PyBond` pattern in `bond.rs` for `StructuredCredit`
//! (the `Instrument`) and the `PyFixedLegSpec` pattern in `legs/` for
//! the flat sub-models. Deep sub-configs (`WaterfallRules`,
//! `CreditModelConfig`'s stochastic specs, `DealFees`,
//! `MarketConditions`, `DelinquencyModel`,
//! `CardPortfolioSpec`, the CMBS `PoolAsset` sub-specs, floating
//! `RateSpec`) stay dict sub-fields per the nested-spec rule;
//! every builder setter accepts a dict for them.
//!
//! `DealType` and `TrancheSeniority` have no `#[serde(rename_all)]` in Rust —
//! their wire representation is PascalCase/acronym (`"abs"`, `"clo"`,
//! `"Senior"`, ...). This binding accepts exactly that wire casing at the
//! Python surface, routed through the generic `parse_label` helper like
//! every other typed instrument on this branch, so `to_json()` output round-
//! trips directly back into these constructors without any translation.

use pyo3::prelude::*;

mod asset_pool;
mod borrowing_base;
mod call_assumption;
mod coverage_rules;
mod deal;
mod diagnostics;
mod equity_metrics;
mod hedge_swap;
mod pool_asset;
mod pool_report;
mod pool_stats;
mod rep_line;
mod simulation_run;
mod specs;
mod standard_deal_params;
mod stochastic_result;
mod structured_credit_tranche;
mod tranche;
mod tranche_analytics;
mod tranche_cashflows;
mod tranche_structure;
mod waterfall;

pub(crate) use asset_pool::PyAssetPool;
pub(crate) use borrowing_base::{
    PyAdvanceRate, PyBorrowingBaseRules, PyConcentrationLimit, PyEligibilityRule,
};
pub(crate) use call_assumption::PyCallAssumption;
pub(crate) use coverage_rules::PyCoverageRules;
pub(crate) use deal::{PyStructuredCredit, PyStructuredCreditBuilder};
pub(crate) use diagnostics::PySimulationDiagnostics;
pub(crate) use equity_metrics::PyEquityMetrics;
pub(crate) use hedge_swap::PyHedgeSwap;
pub(crate) use pool_asset::PyPoolAsset;
pub(crate) use rep_line::PyRepLine;
pub(crate) use simulation_run::PySimulationRun;
pub(crate) use specs::{
    PyBalloonSpec, PyLiquidationSpec, PyPrepaymentPenalty, PySpecialServicingSpec,
};
pub(crate) use standard_deal_params::PyStandardDealParams;
pub(crate) use stochastic_result::PyStochasticPricingResult;
pub(crate) use structured_credit_tranche::PyStructuredCreditTranche;
pub(crate) use tranche::{PyTranche, PyTrancheBuilder};
pub(crate) use tranche_cashflows::PyTrancheCashflows;
pub(crate) use tranche_structure::PyTrancheStructure;
pub(crate) use waterfall::PyWaterfall;

/// Register related classes and functions on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRepLine>()?;
    m.add_class::<PyPoolAsset>()?;
    m.add_class::<PyAssetPool>()?;
    m.add_class::<PyTranche>()?;
    m.add_class::<PyTrancheBuilder>()?;
    m.add_class::<PyTrancheStructure>()?;
    m.add_class::<PyCallAssumption>()?;
    m.add_class::<PyCoverageRules>()?;
    m.add_class::<PyHedgeSwap>()?;
    m.add_class::<PyWaterfall>()?;
    m.add_class::<PyStandardDealParams>()?;
    m.add_class::<PyStochasticPricingResult>()?;
    m.add_class::<PySimulationDiagnostics>()?;
    m.add_class::<PySimulationRun>()?;
    m.add_class::<PyTrancheCashflows>()?;
    m.add_class::<PyEquityMetrics>()?;
    m.add_class::<pool_stats::PyPoolStats>()?;
    m.add_function(wrap_pyfunction!(pool_stats::calculate_pool_stats, m)?)?;
    m.add_class::<pool_report::PyPoolConcentrationEntry>()?;
    m.add_class::<pool_report::PyPoolReport>()?;
    m.add_function(wrap_pyfunction!(pool_report::pool_report, m)?)?;
    m.add_class::<PyBalloonSpec>()?;
    m.add_class::<PyPrepaymentPenalty>()?;
    m.add_class::<PySpecialServicingSpec>()?;
    m.add_class::<PyLiquidationSpec>()?;
    m.add_class::<PyEligibilityRule>()?;
    m.add_class::<PyAdvanceRate>()?;
    m.add_class::<PyConcentrationLimit>()?;
    m.add_class::<PyBorrowingBaseRules>()?;
    tranche_analytics::register(m)?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
///
/// Extend this list (sorted) when adding a class or function here; `mod.rs`
/// merges every submodule list so registration stays in one place per file.
pub(crate) const EXPORTS: &[&str] = &[
    "AdvanceRate",
    "AssetPool",
    "BalloonSpec",
    "BorrowingBaseRules",
    "CallAssumption",
    "ConcentrationLimit",
    "CoverageRules",
    "EligibilityRule",
    "EquityMetrics",
    "HedgeSwap",
    "LiquidationSpec",
    "OasResult",
    "PoolAsset",
    "PoolConcentrationEntry",
    "PoolReport",
    "PoolStats",
    "PrepaymentPenalty",
    "RepLine",
    "ScenarioTable",
    "SimulationDiagnostics",
    "SimulationRun",
    "SpecialServicingSpec",
    "StandardDealParams",
    "StochasticPricingResult",
    "Tranche",
    "TrancheBuilder",
    "TrancheCashflows",
    "TrancheMetrics",
    "TrancheStructure",
    "Waterfall",
    "calculate_pool_stats",
    "calculate_yield_risk",
    "pool_report",
    "tranche_breakeven_cdr",
    "tranche_discount_margin",
    "tranche_metrics",
    "tranche_oas",
    "tranche_scenario_table",
];
