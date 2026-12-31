//! Python bindings for structural credit model specifications.

mod entity_recovery;
pub(crate) mod lgd;
mod liability_management;
mod lme_recovery;
mod migration;
mod pd;
mod scoring;
pub(crate) use scoring::PyScoringResult;
mod merton;
mod paths;
mod rating;
mod recovery_hazard;
mod toggle;

use crate::bindings::pydoc::pydoc;
pub(crate) use merton::PyMertonModel;
use merton::{PyAssetDynamics, PyBarrierType, PyMertonReport, merton_report};
use paths::PySimulatedPaths;
use pyo3::prelude::*;
use pyo3::types::PyModule;
pub(crate) use rating::PyRatingFactorTable;
pub(crate) use recovery_hazard::{PyDynamicRecoverySpec, PyEndogenousHazardSpec};
use toggle::PyCreditState;
pub(crate) use toggle::PyToggleExerciseModel;

pub(crate) fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "credit",
        pydoc!("finstack_quant.models.credit", "__module__"),
        &[
            "AssetDynamics",
            "CreditState",
            "DynamicRecoverySpec",
            "EndogenousHazardSpec",
            "MertonBarrierType",
            "MertonModel",
            "MertonReport",
            "RatingFactorTable",
            "SimulatedPaths",
            "ToggleExerciseModel",
            "entity_recovery",
            "lgd",
            "liability_management",
            "lme_recovery",
            "merton_report",
            "migration",
            "pd",
            "scoring",
        ],
        |m| {
            m.add_class::<PyAssetDynamics>()?;
            m.add_class::<PyBarrierType>()?;
            m.add_class::<PyMertonModel>()?;
            m.add_class::<PyMertonReport>()?;
            m.add_class::<PySimulatedPaths>()?;
            m.add_class::<PyDynamicRecoverySpec>()?;
            m.add_class::<PyEndogenousHazardSpec>()?;
            m.add_class::<PyCreditState>()?;
            m.add_class::<PyToggleExerciseModel>()?;
            m.add_class::<PyRatingFactorTable>()?;
            m.add_function(wrap_pyfunction!(merton_report, m)?)?;
            scoring::register(m)?;
            pd::register(m)?;
            lgd::register(m)?;
            migration::register(m)?;
            entity_recovery::register(m)?;
            liability_management::register(m)?;
            lme_recovery::register(m)?;
            Ok(())
        },
    )
}
