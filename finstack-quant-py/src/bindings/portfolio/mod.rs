//! Python bindings for the `finstack-quant-portfolio` crate.
//!
//! Portfolios are built either through the typed `Portfolio.builder(...)`
//! (wrapping the Rust `PortfolioBuilder`) or from canonical `PortfolioSpec`
//! JSON; results are typed wrappers with `to_json` / `from_json` twins, and
//! end-to-end pipeline functions accept the typed handles directly.

mod allocation;
mod attribution;
mod brinson;
pub(crate) mod cashflows;
pub(crate) mod container;
mod credit_allocation;
mod excess_return;
mod exposure;
mod factor_brinson;
pub(crate) mod factor_model;
mod fi_attribution;
mod grid_attribution;
mod margin;
mod materialization;
mod metrics;
pub(crate) mod optimization;
mod performance;
mod primitive;
mod replay;
mod results;
mod scenarios;
mod schema;
pub(crate) mod sensitivity;
pub(crate) mod valuation;

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the `portfolio` submodule on the parent module.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "portfolio")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "__module__"),
    )?;
    m.add(
        "PortfolioError",
        py.get_type::<crate::errors::PortfolioError>(),
    )?;
    let contract_validation_error = py.get_type::<crate::errors::ContractValidationError>();
    contract_validation_error.setattr("report", py.None())?;
    m.add("ContractValidationError", contract_validation_error)?;
    m.add(
        "UnsupportedContractVersionError",
        py.get_type::<crate::errors::UnsupportedContractVersionError>(),
    )?;
    m.add(
        "MissingContractVersionError",
        py.get_type::<crate::errors::MissingContractVersionError>(),
    )?;
    m.add(
        "MalformedContractSchemaError",
        py.get_type::<crate::errors::MalformedContractSchemaError>(),
    )?;
    m.add(
        "ContractLimitExceededError",
        py.get_type::<crate::errors::ContractLimitExceededError>(),
    )?;

    container::register(py, &m)?;
    valuation::register(py, &m)?;
    results::register(py, &m)?;
    metrics::register(py, &m)?;
    cashflows::register(py, &m)?;
    scenarios::register(py, &m)?;
    materialization::register(py, &m)?;
    attribution::register(py, &m)?;
    optimization::register(py, &m)?;
    allocation::register(py, &m)?;
    m.add_class::<credit_allocation::PyCreditAllocation>()?;
    m.add_function(wrap_pyfunction!(credit_allocation::credit_allocation, &m)?)?;
    replay::register(py, &m)?;
    factor_model::register(py, &m)?;
    primitive::register(py, &m)?;
    sensitivity::register(py, &m)?;
    brinson::register(py, &m)?;
    fi_attribution::register(py, &m)?;
    performance::register(py, &m)?;
    excess_return::register(py, &m)?;
    grid_attribution::register(py, &m)?;
    factor_brinson::register(py, &m)?;
    margin::register(py, &m)?;
    exposure::register(&m)?;

    let exports = vec![
        "PortfolioError",
        "ContractValidationError",
        "UnsupportedContractVersionError",
        "MissingContractVersionError",
        "MalformedContractSchemaError",
        "ContractLimitExceededError",
        "Portfolio",
        "PortfolioBuilder",
        "Position",
        "PositionValue",
        "ReconciliationReport",
        "InstrumentArtifactCache",
        "MaterializationReport",
        "PortfolioValuation",
        "ScenarioAttributionView",
        "ScenarioRevalueView",
        "ScenarioPnl",
        "ScenarioPnlBatchItem",
        "PortfolioResult",
        "PortfolioMetrics",
        "CreditAllocation",
        "PortfolioCashflowPositionSummary",
        "PortfolioCashflows",
        "PortfolioAttribution",
        "BrinsonPeriodResult",
        "CarinoLinkedAttribution",
        "FiAttributionResult",
        "FiAttributionConfig",
        "FiPositionSnapshot",
        "FiQuote",
        "FiQuoteLeg",
        "FiReportingBasis",
        "FiCarinoLinkedResult",
        "DurationCellTable",
        "ExcessReturnResult",
        "GridAttributionResult",
        "GridCarinoLinkedResult",
        "FactorBrinsonResult",
        "LinkedReturn",
        "ReplayConfig",
        "ReplayResult",
        "ReplayStep",
        "ReplaySummary",
        "StrategyAllocationInput",
        "WeightAllocationSpec",
        "WeightAllocationResult",
        "aggregate_by_book",
        "aggregate_metrics",
        "revalue_affected",
        "value_portfolio",
        "aggregate_full_cashflows",
        "apply_scenario_and_revalue",
        "attribute_scenario_pnl",
        "scenario_pnl",
        "historical_risk_source",
        "attribute_portfolio_pnl",
        "allocate_weights",
        "credit_allocation",
        "optimize_portfolio",
        "rebalance_from_spec",
        "replay_portfolio",
        "brinson_fachler",
        "brinson_linked",
        "carino_link",
        "campisi_attribution",
        "campisi_carino_link",
        "cell_returns_from_curves",
        "cell_returns_from_reference",
        "excess_returns",
        "factor_brinson_attribution",
        "grid_attribution",
        "grid_carino_link",
        "twrr_modified_dietz",
        "twrr_linked",
        "mwr_xirr",
        "mwr_xirr_from_period",
        "FactorPnlProfile",
        "compute_factor_sensitivities",
        "compute_pnl_profiles",
        // portfolio-owned factor workflow result classes
        "FactorContributionDelta",
        "WhatIfResult",
        "StressResult",
        "StressPnl",
        "FactorModel",
        "PositionAssignment",
        "UnmatchedEntry",
        "FactorAssignmentReport",
        "LevelVolContribution",
        "PositionVolContribution",
        "CreditVolReport",
        "build_credit_vol_report",
        "PortfolioPrimitiveExposureReport",
        "primitive_exposures",
        // optimization spec/result classes
        "WeightingScheme",
        "MissingMetricPolicy",
        "Inequality",
        "TradeDirection",
        "TradeType",
        "PerPositionMetric",
        "PositionFilter",
        "MetricExpr",
        "Objective",
        "Constraint",
        "CandidatePosition",
        "TradeUniverse",
        "OptimizationStatus",
        "TradeSpec",
        "PortfolioOptimizationSpec",
        "PortfolioOptimizationResult",
        // portfolio margin aggregation
        "CsrQuoteClassification",
        "CsrQuoteSource",
        "PortfolioFrtbConfig",
        "PortfolioFrtbSensitivitiesResult",
        "ExposureCashVm",
        "ExposureSimulationConfig",
        "CsrQuoteDelta",
        "portfolio_frtb_sensitivities",
        "portfolio_exposure_profile",
        "instrument_exposure_profile",
        "csr_quote_delta",
        "GirrQuoteDelta",
        "GirrQuoteTarget",
        "girr_quote_delta",
        "NettingSetMargin",
        "PortfolioMarginResult",
        "portfolio_margin",
        "schema",
    ];

    schema::register(py, &m)?;
    let all = PyList::new(py, exports)?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
