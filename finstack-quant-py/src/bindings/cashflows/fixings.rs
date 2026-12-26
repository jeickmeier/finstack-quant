//! Raw fixing observations and atomic realized-forward materialization.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use pyo3::prelude::*;
use pyo3::types::PyList;

use super::builder::schedule::PyCashFlowSchedule;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::dataframe_utils::optional_real;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{py_getters, wire_methods};
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.fixings", "ProjectedFixing")]
#[pyclass(
    name = "ProjectedFixing",
    module = "finstack_quant.cashflows.fixings",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyProjectedFixing {
    pub(crate) inner: ProjectedFixing,
}

wire_methods!(
    PyProjectedFixing,
    ProjectedFixing,
    "ProjectedFixing",
    module = "finstack_quant.cashflows.fixings"
);

crate::bindings::macros::serde_repr!(PyProjectedFixing, "ProjectedFixing");

#[pymethods]
impl PyProjectedFixing {
    #[doc = pydoc!("finstack_quant.cashflows.fixings", "ProjectedFixing.__init__")]
    #[new]
    #[pyo3(signature = (series_id, date, value=None))]
    fn new(
        series_id: String,
        date: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = optional_real)] value: Option<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: ProjectedFixing {
                series_id,
                date: py_to_date(date)?,
                value,
            },
        })
    }
}

crate::bindings::macros::py_py_getters!(PyProjectedFixing("ProjectedFixing", module = "finstack_quant.cashflows.fixings") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.date);
});

py_getters!(PyProjectedFixing("ProjectedFixing", module = "finstack_quant.cashflows.fixings") |s| {
    series_id -> &str = &s.inner.series_id;
    value -> Option<f64> = s.inner.value;
});

#[doc = pydoc!("finstack_quant.cashflows.fixings", "materialize_fixings")]
#[pyfunction]
fn materialize_fixings(
    py: Python<'_>,
    market: &PyMarketContext,
    schedules: Vec<PyRef<'_, PyCashFlowSchedule>>,
    old_date: &Bound<'_, PyAny>,
    new_date: &Bound<'_, PyAny>,
) -> PyResult<PyMarketContext> {
    let old_date = py_to_date(old_date)?;
    let new_date = py_to_date(new_date)?;
    let market = &market.inner;
    let schedules: Vec<_> = schedules.iter().map(|schedule| &schedule.inner).collect();
    let observations = schedules
        .into_iter()
        .flat_map(|schedule| &schedule.get_meta().projected_fixings);
    py.detach(|| {
        finstack_quant_cashflows::fixings::materialize_fixings(
            market,
            observations,
            old_date,
            new_date,
        )
    })
    .map(PyMarketContext::from_inner)
    .map_err(core_to_py)
}

pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "fixings")?;
    module.setattr(
        "__doc__",
        pydoc!("finstack_quant.cashflows.fixings", "__module__"),
    )?;
    module.add_class::<PyProjectedFixing>()?;
    module.add_function(wrap_pyfunction!(materialize_fixings, &module)?)?;
    module.setattr(
        "__all__",
        PyList::new(py, ["ProjectedFixing", "materialize_fixings"])?,
    )?;
    crate::bindings::module_utils::attach_submodule(parent, &module)
}
