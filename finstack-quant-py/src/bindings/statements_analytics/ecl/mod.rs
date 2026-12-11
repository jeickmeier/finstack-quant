//! Python bindings for Expected Credit Loss (ECL) / IFRS 9 / CECL.
//!
//! Exposes the simplified staging-and-measurement workflow:
//!
//! - `Exposure` — a wrapper around the Rust `Exposure` (EAD, LGD, EIR,
//!   maturity, rating, and staging metadata).
//! - `Stage`, `StagingConfig`, `QualitativeFlags`, `StageResult` — typed
//!   staging inputs and output.
//! - `classify_stage` — IFRS 9 three-stage classification with audit trail.
//! - `EclConfig`, `compute_ecl` / `compute_ecl_weighted` — single-scenario
//!   and probability-weighted ECL under a bucket width and LGD methodology,
//!   returning the full `WeightedEclResult` (per-scenario `EclResult` with
//!   `EclBucket` rows).
//! - `CeclConfig`, `CeclResult`, `compute_cecl` — US GAAP ASC 326 lifetime
//!   ECL with forecast reversion or the WARM loss-rate method.
//!
//! PD term structures are passed as ``[(time_years, cumulative_pd), ...]``
//! knots; a ``(0.0, 0.0)`` anchor is inserted when absent.

mod cecl;
mod impaired;
mod model;
mod staging;

use cecl::{PyCeclConfig, PyCeclResult, compute_cecl};
use impaired::{
    PyImpairedEclResult, PyImpairedEclScenario, PyImpairedExposure, PyRecoveryEvidence,
    PyWeightedImpairedEclResult, compute_impaired_ecl, compute_impaired_ecl_weighted,
};
pub use model::{PyEclBucket, PyEclResult, PyExposure, PyWeightedEclResult};
use model::{PyEclConfig, PyEclScenario, PyEclScenarioOutcome, compute_ecl, compute_ecl_weighted};
use pyo3::prelude::*;
use staging::classify_stage;
pub use staging::{PyQualitativeFlags, PyStage, PyStageResult, PyStagingConfig};

/// Register ECL types and functions on the `statements_analytics` submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyImpairedEclScenario>()?;
    m.add_class::<PyWeightedImpairedEclResult>()?;
    m.add_function(wrap_pyfunction!(compute_impaired_ecl_weighted, m)?)?;
    m.add_class::<PyImpairedExposure>()?;
    m.add_class::<PyRecoveryEvidence>()?;
    m.add_class::<PyImpairedEclResult>()?;
    m.add_function(wrap_pyfunction!(compute_impaired_ecl, m)?)?;
    m.add_class::<PyStage>()?;
    m.add_class::<PyQualitativeFlags>()?;
    m.add_class::<PyStagingConfig>()?;
    m.add_class::<PyStageResult>()?;
    m.add_class::<PyExposure>()?;
    m.add_class::<PyEclBucket>()?;
    m.add_class::<PyEclResult>()?;
    m.add_class::<PyEclScenario>()?;
    m.add_class::<PyEclScenarioOutcome>()?;
    m.add_class::<PyWeightedEclResult>()?;
    m.add_class::<PyEclConfig>()?;
    m.add_class::<PyCeclConfig>()?;
    m.add_class::<PyCeclResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_cecl, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(classify_stage, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_ecl, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_ecl_weighted, m)?)?;
    Ok(())
}
