//! Raw fixing observations and atomic realized-forward materialization.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use pyo3::prelude::*;
use pyo3::types::PyList;

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::dataframe_utils::real;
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
    fn new(
        index_id: &str,
        date: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = real)] value: f64,
        as_of: &Bound<'_, PyAny>,
        source: &str,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: ProjectedFixing::new(
                index_id,
                py_to_date(date)?,
                value,
                py_to_date(as_of)?,
                source,
            )
            .map_err(core_to_py)?,
        })
    }
}

crate::bindings::macros::py_py_getters!(PyProjectedFixing("ProjectedFixing", module = "finstack_quant.cashflows.fixings") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.date());
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of());
});

py_getters!(PyProjectedFixing("ProjectedFixing", module = "finstack_quant.cashflows.fixings") |s| {
    index_id -> &str = s.inner.index_id();
    source -> &str = s.inner.source();
    value -> f64 = s.inner.value();
});

#[doc = pydoc!("finstack_quant.cashflows.fixings", "materialize_fixings")]
#[pyfunction]
fn materialize_fixings(
    py: Python<'_>,
    market: &PyMarketContext,
    required: Vec<(String, Bound<'_, PyAny>)>,
    projections: Vec<PyRef<'_, PyProjectedFixing>>,
) -> PyResult<PyMarketContext> {
    let required = required
        .into_iter()
        .map(|(id, date)| Ok((id, py_to_date(&date)?)))
        .collect::<PyResult<Vec<_>>>()?;
    let projections = projections
        .iter()
        .map(|row| row.inner.clone())
        .collect::<Vec<_>>();
    let market = &market.inner;
    py.detach(|| {
        finstack_quant_cashflows::fixings::materialize_fixings(market, &required, &projections)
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
