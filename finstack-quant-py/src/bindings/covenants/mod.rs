//! Python bindings for the `finstack-quant-covenants` crate.
//!
//! Typed covenant definitions (`Covenant`, `CovenantType`, `CovenantSpec`,
//! `ThresholdSchedule`, `CovenantWaiver`, ...), the `CovenantEngine`
//! evaluator, template packages, and DataFrame-backed breach forecasting.

mod engine;
mod forecast;
mod report;
mod schema;
mod spec;

pub(super) use engine::PyCovenantEngine;
use engine::{PyCovenantBreach, PyCovenantWindow};
use forecast::{PyBatchCovenantForecast, PyCovenantForecast};
pub(super) use forecast::{PyCovenantForecastConfig, PyFutureBreach};
use report::PyCovenantReport;
use spec::{
    PyComparisonRounding, PyConsequenceConflictPolicy, PyCovenant, PyCovenantConsequence,
    PyCovenantSpec, PyCovenantType, PyCovenantWaiver, PyCureRecord, PySpringingCondition,
    PyThresholdSchedule,
};

use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

/// Register the `finstack_quant.covenants` Python namespace.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "covenants")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.covenants", "__module__"),
    )?;

    m.add_class::<PyBatchCovenantForecast>()?;
    m.add_class::<PyComparisonRounding>()?;
    m.add_class::<PyConsequenceConflictPolicy>()?;
    m.add_class::<PyCovenant>()?;
    m.add_class::<PyCovenantBreach>()?;
    m.add_class::<PyCovenantConsequence>()?;
    m.add_class::<PyCovenantEngine>()?;
    m.add_class::<PyCovenantForecast>()?;
    m.add_class::<PyCovenantForecastConfig>()?;
    m.add_class::<PyCovenantReport>()?;
    m.add_class::<PyCovenantSpec>()?;
    m.add_class::<engine::PyCovenantTemplate>()?;
    m.add_class::<PyCovenantType>()?;
    m.add_class::<PyCovenantWaiver>()?;
    m.add_class::<PyCovenantWindow>()?;
    m.add_class::<PyCureRecord>()?;
    m.add_class::<PyFutureBreach>()?;
    m.add_class::<PySpringingCondition>()?;
    m.add_class::<PyThresholdSchedule>()?;
    m.add_function(wrap_pyfunction!(forecast::breaches_table, &m)?)?;
    m.add_function(wrap_pyfunction!(engine::covenant_template, &m)?)?;
    m.add_function(wrap_pyfunction!(forecast::forecast_breaches, &m)?)?;
    m.add_function(wrap_pyfunction!(forecast::forecast_covenant, &m)?)?;
    m.add_function(wrap_pyfunction!(engine::reports_table, &m)?)?;
    schema::register(py, &m)?;

    let all = PyList::new(
        py,
        [
            "BatchCovenantForecast",
            "ComparisonRounding",
            "ConsequenceConflictPolicy",
            "Covenant",
            "CovenantBreach",
            "CovenantConsequence",
            "CovenantEngine",
            "CovenantForecast",
            "CovenantForecastConfig",
            "CovenantReport",
            "CovenantSpec",
            "CovenantTemplate",
            "CovenantType",
            "CovenantWaiver",
            "CovenantWindow",
            "CureRecord",
            "FutureBreach",
            "SpringingCondition",
            "ThresholdSchedule",
            "breaches_table",
            "covenant_template",
            "forecast_breaches",
            "forecast_covenant",
            "reports_table",
            "schema",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
