//! Python bindings for DCF, WACC and the orchestrated corporate analysis.
//!
//! Typed inputs (`TerminalValueSpec`, `EquityBridge`, `ValuationDiscounts`,
//! `LboCheckPolicies`) and typed results (`CorporateValuationResult`,
//! `DcfShockReport`, `CorporateAnalysis`) wrap the Rust types one-to-one.

mod corporate;
mod goal_seek;
mod inputs;
mod sensitivity;

pub use corporate::{PyCorporateAnalysis, PyLboCheckPolicies, PyWaccInputs};
use corporate::{run_corporate_analysis, wacc};
use goal_seek::{PyDcfGoalSeekResult, PyDcfGoalSeekSpec, dcf_goal_seek};
pub(crate) use inputs::PyStatementValuationCut;
use inputs::{
    PyCorporateDcfRequest, PyDcfInputs, PyDcfOptions, PyDcfProjection, PyTerminalFcffBasis,
    evaluate_dcf, evaluate_dcf_from_results,
};
pub use inputs::{PyEquityBridge, PyTerminalValueSpec, PyValuationDiscounts};
use pyo3::prelude::*;
pub use sensitivity::PyCorporateValuationResult;
use sensitivity::{
    PyDcfDistributionResult, PyDcfSensitivityEndpoint, PyDcfSensitivityGridResult,
    PyDcfSensitivityGridSpec, PyDcfSensitivityPair, PyDcfShockReport, dcf_sensitivity_grid,
    dcf_sensitivity_on_results, evaluate_dcf_monte_carlo,
};

/// Register valuation types and functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDcfDistributionResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(evaluate_dcf_monte_carlo, m)?)?;
    m.add_class::<PyDcfInputs>()?;
    m.add_class::<PyDcfOptions>()?;
    m.add_class::<PyStatementValuationCut>()?;
    m.add_class::<PyTerminalFcffBasis>()?;
    m.add_class::<PyDcfProjection>()?;
    m.add_class::<PyCorporateDcfRequest>()?;
    m.add_class::<PyDcfGoalSeekSpec>()?;
    m.add_class::<PyDcfGoalSeekResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(dcf_goal_seek, m)?)?;
    m.add_class::<PyDcfSensitivityGridSpec>()?;
    m.add_class::<PyDcfSensitivityGridResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(evaluate_dcf, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(inputs::evaluate_dcf_scenarios, m)?)?;
    m.add_class::<inputs::PyDcfScenarioResults>()?;
    m.add_function(pyo3::wrap_pyfunction!(evaluate_dcf_from_results, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(dcf_sensitivity_grid, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(dcf_sensitivity_on_results, m)?)?;
    m.add_class::<PyTerminalValueSpec>()?;
    m.add_class::<PyEquityBridge>()?;
    m.add_class::<PyValuationDiscounts>()?;
    m.add_class::<PyCorporateValuationResult>()?;
    m.add_class::<PyDcfSensitivityEndpoint>()?;
    m.add_class::<PyDcfSensitivityPair>()?;
    m.add_class::<PyDcfShockReport>()?;
    m.add_class::<PyLboCheckPolicies>()?;
    m.add_class::<PyCorporateAnalysis>()?;
    m.add_class::<PyWaccInputs>()?;
    m.add_function(pyo3::wrap_pyfunction!(wacc, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(run_corporate_analysis, m)?)?;
    Ok(())
}
