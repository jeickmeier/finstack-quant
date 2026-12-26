//! Python bindings for `finstack_quant_factor`.
//!
//! The module mirrors the Rust crate boundary: `FactorCovarianceMatrix` and
//! `FactorModelConfig` sit on `finstack_quant.models.factor` like their Rust
//! crate-root exports; credit hierarchy bindings are registered under
//! `finstack_quant.models.factor.credit`.

use pyo3::prelude::*;

pub(crate) mod config;
pub(crate) mod credit;
pub(crate) mod definitions;
pub(crate) mod risk;
mod schema;
pub(crate) mod sensitivity;

/// Register the `models.factor` Python domain.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "factor",
        crate::bindings::pydoc::pydoc!("finstack_quant.models.factor", "__module__"),
        &[
            "FactorCovarianceMatrix",
            "FactorDefinition",
            "FactorModelConfig",
            "MarketMapping",
            "SensitivityMatrix",
            "credit",
            "risk",
            "schema",
        ],
        |m| {
            crate::bindings::module_utils::register_submodule(
                m,
                "credit",
                crate::bindings::pydoc::pydoc!("finstack_quant.models.factor.credit", "__module__"),
                &[
                    "CreditFactorModel",
                    "CreditCalibrator",
                    "LevelsAtDate",
                    "PeriodDecomposition",
                    "FactorCovarianceForecast",
                    "decompose_levels",
                    "decompose_period",
                ],
                credit::register,
            )?;

            crate::bindings::module_utils::register_submodule(
                m,
                "risk",
                crate::bindings::pydoc::pydoc!("finstack_quant.models.factor.risk", "__module__"),
                &[
                    "FactorContribution",
                    "PositionBudgetEntry",
                    "PositionEsContribution",
                    "PositionFactorContribution",
                    "PositionResidualContribution",
                    "PositionRiskBudget",
                    "PositionRiskDecomposition",
                    "PositionRiskReport",
                    "PositionRiskRequest",
                    "PositionRiskSource",
                    "PositionVarContribution",
                    "RiskBudgetResult",
                    "RiskDecomposition",
                    "RiskMeasure",
                    "StressAttribution",
                    "StressPositionEntry",
                    "TailScenarioBreakdown",
                    "build_stress_attribution",
                    "decompose_factors",
                    "evaluate_risk_budget",
                    "evaluate_risk_budget_from_decomposition",
                    "position_component_var",
                    "position_risk_report",
                ],
                risk::register,
            )?;

            schema::register(py, m)?;

            // Exported at the Rust crate root (`finstack_quant_factor`), so
            // they live on `finstack_quant.models.factor`, not under `credit`.
            m.add_class::<config::PyFactorCovarianceMatrix>()?;
            m.add_class::<config::PyFactorModelConfig>()?;
            m.add_class::<definitions::PyFactorDefinition>()?;
            m.add_class::<definitions::PyMarketMapping>()?;
            m.add_class::<sensitivity::PySensitivityMatrix>()?;
            Ok(())
        },
    )
}
