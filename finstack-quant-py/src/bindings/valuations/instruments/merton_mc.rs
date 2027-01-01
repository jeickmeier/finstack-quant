//! Python bindings for Merton Monte Carlo PIK bond pricing types.

use crate::bindings::dataframe_utils::real;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::models::capture::PyPricingCapture;
use crate::bindings::models::credit::{
    PyDynamicRecoverySpec, PyEndogenousHazardSpec, PyMertonModel, PyToggleExerciseModel,
};
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::bond::pricing::merton_mc::{
    MertonMcResult, PathStatistics,
};
use finstack_quant_valuations::instruments::fixed_income::{
    BarrierCrossing, MertonMcCalibrationSpec, MertonMcConfig, PikMode, PikSchedule,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikMode")]
#[pyclass(
    name = "PikMode",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone, Copy)]
pub(crate) struct PyPikMode {
    pub(crate) inner: PikMode,
}

impl PyPikMode {
    pub(crate) fn from_inner(inner: PikMode) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPikMode {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikMode.cash")]
    #[staticmethod]
    fn cash() -> Self {
        Self {
            inner: PikMode::Cash,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikMode.pik")]
    #[staticmethod]
    fn pik() -> Self {
        Self {
            inner: PikMode::Pik,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikMode.split")]
    #[staticmethod]
    fn split(cash_fraction: &Bound<'_, PyAny>) -> PyResult<Self> {
        let cash_fraction = crate::bindings::core::money::decimal_from_py(cash_fraction)?;
        PikMode::split(cash_fraction)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikMode.toggle")]
    #[staticmethod]
    fn toggle(
        #[pyo3(from_py_with = real)] cash_rate: f64,
        #[pyo3(from_py_with = real)] pik_rate: f64,
    ) -> PyResult<Self> {
        PikMode::toggle(cash_rate, pik_rate)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        match self.inner {
            PikMode::Cash => "PikMode.cash()".to_string(),
            PikMode::Pik => "PikMode.pik()".to_string(),
            PikMode::Toggle {
                cash_rate,
                pik_rate,
            } => format!("PikMode.toggle({cash_rate}, {pik_rate})"),
            PikMode::Split { cash_fraction } => {
                format!("PikMode.split(cash_fraction={cash_fraction})")
            }
        }
    }
}

crate::bindings::macros::wire_methods!(
    PyPikMode,
    PikMode,
    "PikMode",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikSchedule")]
#[pyclass(
    name = "PikSchedule",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyPikSchedule {
    pub(crate) inner: PikSchedule,
}

#[pymethods]
impl PyPikSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikSchedule.uniform")]
    #[staticmethod]
    fn uniform(mode: PyRef<'_, PyPikMode>) -> Self {
        Self {
            inner: PikSchedule::Uniform(mode.inner),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikSchedule.stepped")]
    #[staticmethod]
    fn stepped(steps: Vec<(Bound<'_, PyAny>, PyRef<'_, PyPikMode>)>) -> PyResult<Self> {
        let steps = steps
            .into_iter()
            .map(|(t, mode)| Ok((real(&t)?, mode.inner)))
            .collect::<PyResult<_>>()?;
        PikSchedule::stepped(steps)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PikSchedule.mode_at")]
    fn mode_at(&self, #[pyo3(from_py_with = real)] t: f64) -> PyResult<PyPikMode> {
        self.inner
            .mode_at(t)
            .map(PyPikMode::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        match &self.inner {
            PikSchedule::Uniform(mode) => format!(
                "PikSchedule.uniform({})",
                PyPikMode::from_inner(*mode).__repr__()
            ),
            PikSchedule::Stepped(steps) => {
                let items: Vec<String> = steps
                    .iter()
                    .map(|(t, mode)| format!("({t}, {})", PyPikMode::from_inner(*mode).__repr__()))
                    .collect();
                format!("PikSchedule.stepped([{}])", items.join(", "))
            }
        }
    }
}

crate::bindings::macros::wire_methods!(
    PyPikSchedule,
    PikSchedule,
    "PikSchedule",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "BarrierCrossing")]
#[pyclass(
    name = "BarrierCrossing",
    module = "finstack_quant.valuations.instruments",
    frozen,
    eq,
    hash
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PyBarrierCrossing {
    pub(crate) inner: BarrierCrossing,
}

crate::bindings::macros::label_enum!(
    PyBarrierCrossing,
    BarrierCrossing,
    "BarrierCrossing",
    module = "finstack_quant.valuations.instruments._merton_mc",
    serde_label,
    {
        DISCRETE => Discrete,
        BROWNIAN_BRIDGE => BrownianBridge,
    }
);

crate::bindings::macros::wire_methods!(
    PyBarrierCrossing,
    BarrierCrossing,
    "BarrierCrossing",
    module = "finstack_quant.valuations.instruments._merton_mc",
    json_only
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "PathStatistics")]
#[pyclass(
    name = "PathStatistics",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyPathStatistics {
    pub(crate) inner: PathStatistics,
}

impl PyPathStatistics {
    pub(crate) fn from_inner(inner: PathStatistics) -> Self {
        Self { inner }
    }
}

crate::bindings::macros::serde_repr!(PyPathStatistics, "PathStatistics");
crate::bindings::macros::wire_methods!(
    PyPathStatistics,
    PathStatistics,
    "PathStatistics",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

crate::bindings::macros::py_getters!(PyPathStatistics("PathStatistics", module = "finstack_quant.valuations.instruments._merton_mc") |s| {
    default_rate -> f64 = s.inner.default_rate;

    defaulted_paths -> usize = s.inner.defaulted_paths;

    surviving_paths -> usize = s.inner.surviving_paths;

    avg_default_time -> Option<f64> = s.inner.avg_default_time;

    avg_terminal_notional -> Option<f64> = s.inner.avg_terminal_notional;

    avg_recovery_rate -> Option<f64> = s.inner.avg_recovery_rate;

    pik_exercise_rate -> f64 = s.inner.pik_exercise_rate;

    pik_event_count -> usize = s.inner.pik_event_count;

    eligible_coupon_event_count -> usize = s.inner.eligible_coupon_event_count;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcResult")]
#[pyclass(
    name = "MertonMcResult",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMertonMcResult {
    pub(crate) inner: MertonMcResult,
}

impl PyMertonMcResult {
    pub(crate) fn from_inner(inner: MertonMcResult) -> Self {
        Self { inner }
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyMertonMcResult,
    "MertonMcResult",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

crate::bindings::macros::serde_repr!(PyMertonMcResult, "MertonMcResult");
crate::bindings::macros::wire_methods!(
    PyMertonMcResult,
    MertonMcResult,
    "MertonMcResult",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

#[pymethods]
impl PyMertonMcResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcResult.capture")]
    #[getter]
    fn capture(slf: &Bound<'_, Self>) -> Option<PyPricingCapture> {
        PyPricingCapture::from_parent(slf, |owner| owner.get().inner.capture.as_ref())
    }
}

crate::bindings::macros::py_getters!(PyMertonMcResult("MertonMcResult", module = "finstack_quant.valuations.instruments._merton_mc") |s| {
    clean_price_pct -> Option<f64> = s.inner.clean_price_pct;

    dirty_price_pct -> f64 = s.inner.dirty_price_pct;

    expected_loss -> Option<f64> = s.inner.expected_loss;

    path_pv_dispersion_fraction -> f64 = s.inner.path_pv_dispersion_fraction;

    expected_shortfall_95 -> Option<f64> = s.inner.expected_shortfall_95;

    average_pik_fraction -> f64 = s.inner.average_pik_fraction;

    effective_spread_bp -> Option<f64> = s.inner.effective_spread_bp;

    path_statistics -> PyPathStatistics =
        PyPathStatistics::from_inner(s.inner.path_statistics.clone());

    num_paths -> usize = s.inner.num_paths;

    num_simulated_paths -> usize = s.inner.num_simulated_paths;

    standard_error -> f64 = s.inner.standard_error;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcCalibrationSpec")]
#[pyclass(
    name = "MertonMcCalibrationSpec",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMertonMcCalibrationSpec {
    pub(crate) inner: MertonMcCalibrationSpec,
}

#[pymethods]
impl PyMertonMcCalibrationSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcCalibrationSpec.__init__")]
    #[new]
    #[pyo3(signature = (target, parameter, low_paths, max_iterations, tolerance_pv, bracket=None, seed=None))]
    #[pyo3(
        text_signature = "(target, parameter, low_paths, max_iterations, tolerance_pv, bracket=None, seed=None)"
    )]
    fn new(
        target: &Bound<'_, PyAny>,
        parameter: &str,
        low_paths: usize,
        max_iterations: usize,
        tolerance_pv: f64,
        bracket: Option<(f64, f64)>,
        seed: Option<u64>,
    ) -> PyResult<Self> {
        let py = target.py();
        let target = crate::bindings::json_bridge::py_to_serde(py, target, "BondQuoteInput")?;
        Ok(Self {
            inner: MertonMcCalibrationSpec {
                target,
                parameter: parse_label(parameter, "calibration parameter")?,
                low_paths,
                max_iterations,
                tolerance_pv,
                bracket,
                seed,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcCalibrationSpec.target")]
    #[getter]
    fn target<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.target)
    }

    fn __repr__(&self) -> String {
        format!(
            "MertonMcCalibrationSpec(target={}, parameter={:?}, low_paths={}, max_iterations={})",
            serde_json::to_string(&self.inner.target).unwrap_or_default(),
            label(&self.inner.parameter).unwrap_or_default(),
            self.inner.low_paths,
            self.inner.max_iterations
        )
    }
}

crate::bindings::macros::py_getters!(PyMertonMcCalibrationSpec("MertonMcCalibrationSpec", module = "finstack_quant.valuations.instruments._merton_mc") |s| {
    parameter -> PyResult<String> = label(&s.inner.parameter);

    low_paths -> usize = s.inner.low_paths;

    max_iterations -> usize = s.inner.max_iterations;

    tolerance_pv -> f64 = s.inner.tolerance_pv;

    bracket -> Option<(f64, f64)> = s.inner.bracket;

    seed -> Option<u64> = s.inner.seed;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig")]
#[pyclass(
    name = "MertonMcConfig",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMertonMcConfig {
    pub(crate) inner: MertonMcConfig,
}

#[pymethods]
impl PyMertonMcConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.__init__")]
    #[new]
    #[pyo3(text_signature = "(merton, recovery_rate, steps_per_year)")]
    fn new(
        merton: PyRef<'_, PyMertonModel>,
        recovery_rate: f64,
        steps_per_year: usize,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: MertonMcConfig::new(merton.inner.clone(), recovery_rate, steps_per_year)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.pik_schedule")]
    #[pyo3(text_signature = "($self, s)")]
    fn pik_schedule(&self, s: PyRef<'_, PyPikSchedule>) -> Self {
        Self {
            inner: self.inner.clone().pik_schedule(s.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.benchmark_pik_schedule")]
    #[pyo3(text_signature = "($self, schedule)")]
    fn benchmark_pik_schedule(&self, schedule: PyRef<'_, PyPikSchedule>) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .clone()
                .benchmark_pik_schedule(schedule.inner.clone())
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.steps_per_year")]
    #[pyo3(text_signature = "($self, n)")]
    fn steps_per_year(&self, n: usize) -> Self {
        Self {
            inner: self.inner.clone().steps_per_year(n),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.barrier_crossing")]
    #[pyo3(text_signature = "($self, p)")]
    fn barrier_crossing(&self, p: PyRef<'_, PyBarrierCrossing>) -> Self {
        Self {
            inner: self.inner.clone().barrier_crossing(p.inner),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.recovery_rate")]
    #[pyo3(text_signature = "($self, r)")]
    fn recovery_rate(&self, r: f64) -> PyResult<Self> {
        Ok(Self {
            inner: self.inner.clone().recovery_rate(r).map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.endogenous_hazard")]
    #[pyo3(text_signature = "($self, h)")]
    fn endogenous_hazard(&self, h: PyRef<'_, PyEndogenousHazardSpec>) -> Self {
        Self {
            inner: self.inner.clone().endogenous_hazard(h.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.dynamic_recovery")]
    #[pyo3(text_signature = "($self, r)")]
    fn dynamic_recovery(&self, r: PyRef<'_, PyDynamicRecoverySpec>) -> Self {
        Self {
            inner: self.inner.clone().dynamic_recovery(r.inner),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.toggle_model")]
    #[pyo3(text_signature = "($self, t)")]
    fn toggle_model(&self, t: PyRef<'_, PyToggleExerciseModel>) -> Self {
        Self {
            inner: self.inner.clone().toggle_model(t.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.calibration")]
    #[pyo3(text_signature = "($self, spec)")]
    fn calibration(&self, spec: PyRef<'_, PyMertonMcCalibrationSpec>) -> Self {
        Self {
            inner: self.inner.clone().calibration(spec.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.calibration_validation_tolerance_pv")]
    #[pyo3(text_signature = "($self, tolerance_pv)")]
    fn calibration_validation_tolerance_pv(&self, tolerance_pv: f64) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .clone()
                .calibration_validation_tolerance_pv(tolerance_pv)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.effective_spread_bracket")]
    #[pyo3(text_signature = "($self, lo, hi)")]
    fn effective_spread_bracket(&self, lo: f64, hi: f64) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .clone()
                .effective_spread_bracket(lo, hi)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._merton_mc", "MertonMcConfig.cashflow_dfs")]
    #[pyo3(text_signature = "($self, dfs)")]
    fn cashflow_dfs(&self, dfs: Vec<(f64, f64)>) -> Self {
        Self {
            inner: self.inner.clone().cashflow_dfs(dfs),
        }
    }
}

crate::bindings::macros::serde_repr!(PyMertonMcConfig, "MertonMcConfig");

crate::bindings::macros::wire_methods!(
    PyMertonMcCalibrationSpec,
    MertonMcCalibrationSpec,
    "MertonMcCalibrationSpec",
    module = "finstack_quant.valuations.instruments._merton_mc"
);

crate::bindings::macros::wire_methods!(
    PyMertonMcConfig,
    MertonMcConfig,
    "MertonMcConfig",
    module = "finstack_quant.valuations.instruments._merton_mc",
    validate
);

pub(crate) const EXPORTS: &[&str] = &[
    "BarrierCrossing",
    "MertonMcCalibrationSpec",
    "MertonMcConfig",
    "MertonMcResult",
    "PathStatistics",
    "PikMode",
    "PikSchedule",
];

/// Register Merton MC types on the instruments submodule.
pub(crate) fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBarrierCrossing>()?;
    m.add_class::<PyMertonMcCalibrationSpec>()?;
    m.add_class::<PyMertonMcConfig>()?;
    m.add_class::<PyMertonMcResult>()?;
    m.add_class::<PyPathStatistics>()?;
    m.add_class::<PyPikMode>()?;
    m.add_class::<PyPikSchedule>()?;
    Ok(())
}
