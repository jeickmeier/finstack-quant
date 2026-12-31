//! Python bindings for `finstack_quant_models::credit::pd` (calibration subset).

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_models::credit::pd::{
    MasterScale, MasterScaleGrade, MasterScaleResult, PdCycleParams,
    central_tendency as core_central_tendency, pit_to_ttc as core_pit_to_ttc,
    ttc_to_pit as core_ttc_to_pit,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.models.credit.pd", "pit_to_ttc")]
#[pyfunction]
#[pyo3(text_signature = "(pd_pit, asset_correlation, cycle_index)")]
fn pit_to_ttc(pd_pit: f64, asset_correlation: f64, cycle_index: f64) -> PyResult<f64> {
    let params = PdCycleParams {
        asset_correlation,
        cycle_index,
    };
    core_pit_to_ttc(pd_pit, &params).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.credit.pd", "ttc_to_pit")]
#[pyfunction]
#[pyo3(text_signature = "(pd_ttc, asset_correlation, cycle_index)")]
fn ttc_to_pit(pd_ttc: f64, asset_correlation: f64, cycle_index: f64) -> PyResult<f64> {
    let params = PdCycleParams {
        asset_correlation,
        cycle_index,
    };
    core_ttc_to_pit(pd_ttc, &params).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.credit.pd", "central_tendency")]
#[pyfunction]
#[pyo3(text_signature = "(annual_default_rates)")]
fn central_tendency(annual_default_rates: Vec<f64>) -> PyResult<f64> {
    core_central_tendency(&annual_default_rates).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScaleGrade")]
#[pyclass(
    module = "finstack_quant.models.credit.pd",
    name = "MasterScaleGrade",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyMasterScaleGrade {
    inner: MasterScaleGrade,
}

py_getters!(PyMasterScaleGrade("MasterScaleGrade", module = "finstack_quant.models.credit.pd") |s| {
    label -> &str = &s.inner.label;
    upper_pd -> f64 = s.inner.upper_pd;
    central_pd -> f64 = s.inner.central_pd;
});

#[pymethods]
impl PyMasterScaleGrade {
    #[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScaleGrade.__init__")]
    #[new]
    #[pyo3(text_signature = "(label, upper_pd, central_pd)")]
    fn new(label: String, upper_pd: f64, central_pd: f64) -> PyResult<Self> {
        let inner = MasterScaleGrade {
            label,
            upper_pd,
            central_pd,
        };
        inner.validate_finite().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::serde_repr!(PyMasterScaleGrade, "MasterScaleGrade");

wire_methods!(
    PyMasterScaleGrade,
    MasterScaleGrade,
    "MasterScaleGrade",
    module = "finstack_quant.models.credit.pd"
);

#[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScaleResult")]
#[pyclass(
    module = "finstack_quant.models.credit.pd",
    name = "MasterScaleResult",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyMasterScaleResult {
    inner: MasterScaleResult,
}

py_getters!(PyMasterScaleResult("MasterScaleResult", module = "finstack_quant.models.credit.pd") |s| {
    grade -> &str = &s.inner.grade;
    scale -> PyMasterScale = PyMasterScale { inner:s.inner.scale.clone() };
    central_pd -> f64 = s.inner.central_pd;
    input_pd -> f64 = s.inner.input_pd;
    grade_index -> usize = s.inner.grade_index;
});

crate::bindings::macros::serde_repr!(PyMasterScaleResult, "MasterScaleResult");

tabular_methods!(
    PyMasterScaleResult,
    "MasterScaleResult",
    module = "finstack_quant.models.credit.pd",
    table = to_table
);
wire_methods!(
    PyMasterScaleResult,
    MasterScaleResult,
    "MasterScaleResult",
    module = "finstack_quant.models.credit.pd"
);

#[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScale")]
#[pyclass(
    module = "finstack_quant.models.credit.pd",
    name = "MasterScale",
    frozen
)]
#[derive(Clone)]
pub struct PyMasterScale {
    inner: MasterScale,
}

#[pymethods]
impl PyMasterScale {
    #[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScale.__init__")]
    #[new]
    #[pyo3(text_signature = "(snapshot, probability_basis, grades)")]
    fn new(
        snapshot: &Bound<'_, PyAny>,
        probability_basis: String,
        grades: Vec<PyMasterScaleGrade>,
    ) -> PyResult<Self> {
        let source =
            crate::bindings::json_bridge::py_to_serde(snapshot.py(), snapshot, "snapshot")?;
        let grades = grades.into_iter().map(|g| g.inner).collect();
        MasterScale::new(source, probability_basis, grades)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScale.map_pd")]
    #[pyo3(text_signature = "($self, pd, basis)")]
    fn map_pd(&self, pd: f64, basis: &str) -> PyResult<PyMasterScaleResult> {
        let result = self.inner.map_pd(pd, basis).map_err(core_to_py)?;
        Ok(PyMasterScaleResult { inner: result })
    }

    #[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScale.map_pds")]
    #[pyo3(text_signature = "($self, pds, basis)")]
    fn map_pds(&self, pds: Vec<f64>, basis: &str) -> PyResult<PyArrowTable> {
        let rows = self.inner.map_pds(&pds, basis).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&MasterScaleResult::table_from_rows(&rows).map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.credit.pd", "MasterScale.__len__")]
    fn __len__(&self) -> usize {
        self.inner.n_grades()
    }
}

serde_repr!(PyMasterScale, "MasterScale");

py_getters!(PyMasterScale("MasterScale", module = "finstack_quant.models.credit.pd") |s| {
    n_grades -> usize = s.inner.n_grades();
    snapshot_id -> String = s.inner.get_snapshot_id().to_owned();
    probability_basis -> String = s.inner.probability_basis().to_owned();
    grades -> Vec<PyMasterScaleGrade> = s
        .inner
        .grades()
        .iter()
        .cloned()
        .map(|inner| PyMasterScaleGrade { inner })
        .collect();
});

tabular_methods!(
    PyMasterScale,
    "MasterScale",
    module = "finstack_quant.models.credit.pd",
    table = to_table
);
wire_methods!(
    PyMasterScale,
    MasterScale,
    "MasterScale",
    module = "finstack_quant.models.credit.pd"
);

/// Build the `finstack_quant.models.credit.pd` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "pd",
        pydoc!("finstack_quant.models.credit.pd", "__module__"),
        &[
            "MasterScale",
            "MasterScaleGrade",
            "MasterScaleResult",
            "central_tendency",
            "pit_to_ttc",
            "ttc_to_pit",
        ],
        |m| {
            m.add_function(wrap_pyfunction!(pit_to_ttc, m)?)?;
            m.add_function(wrap_pyfunction!(ttc_to_pit, m)?)?;
            m.add_function(wrap_pyfunction!(central_tendency, m)?)?;
            m.add_class::<PyMasterScale>()?;
            m.add_class::<PyMasterScaleGrade>()?;
            m.add_class::<PyMasterScaleResult>()?;
            Ok(())
        },
    )
}
