//! Host views over the actual paths and lattice levels retained by Rust.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::integer;
use crate::bindings::extract::require_synchronous;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, index_error, key_error, runtime_error, type_error};
use finstack_quant_models::capture::{PathDataset, PricingCapture, TreeDataset};
use numpy::{PyArray1, PyArray2, PyArray3, PyArrayMethods};
use pyo3::prelude::*;
use pyo3::types::PyInt;
use serde::ser::Error as _;
use serde::{Deserialize, Serialize};

// A streamed block or restored document owns its data. A result getter instead
// keeps its frozen PyO3 parent alive and borrows the field on each operation.
// No Python object is cached on a parent, so the ownership graph is acyclic.
enum View<T> {
    Owned(Box<T>),
    Field(Box<dyn Projection<T>>),
}

trait Projection<T>: Send + Sync {
    fn read(&self) -> Option<&T>;
}

struct Field<P, T> {
    owner: Py<P>,
    project: fn(&Py<P>) -> Option<&T>,
}

impl<P, T> Projection<T> for Field<P, T> {
    fn read(&self) -> Option<&T> {
        (self.project)(&self.owner)
    }
}

impl<T: 'static> View<T> {
    fn field<P: 'static>(parent: &Bound<'_, P>, project: fn(&Py<P>) -> Option<&T>) -> Option<Self> {
        let owner = parent.clone().unbind();
        project(&owner)?;
        Some(Self::Field(Box::new(Field { owner, project })))
    }

    fn read(&self) -> Option<&T> {
        match self {
            Self::Owned(value) => Some(value),
            Self::Field(field) => field.read(),
        }
    }

    fn get(&self) -> PyResult<&T> {
        self.read()
            .ok_or_else(|| runtime_error("missing field on a frozen capture owner"))
    }
}

impl<T: Serialize + 'static> Serialize for View<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.read()
            .ok_or_else(|| S::Error::custom("missing capture field"))?
            .serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for View<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Box::<T>::deserialize(deserializer).map(Self::Owned)
    }
}

#[doc = pydoc!("finstack_quant.models.capture._datasets", "PricingCapture")]
#[pyclass(
    name = "PricingCapture",
    module = "finstack_quant.models.capture",
    frozen
)]
pub(crate) struct PyPricingCapture {
    inner: View<PricingCapture>,
}

impl PyPricingCapture {
    pub(crate) fn from_parent<P: 'static>(
        parent: &Bound<'_, P>,
        project: fn(&Py<P>) -> Option<&PricingCapture>,
    ) -> Option<Self> {
        View::field(parent, project).map(|inner| Self { inner })
    }
}

#[pymethods]
impl PyPricingCapture {
    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PricingCapture.paths")]
    #[getter]
    fn paths(slf: &Bound<'_, Self>) -> Option<PyPathDataset> {
        View::field(slf, |p| p.get().inner.read()?.paths.as_ref())
            .map(|inner| PyPathDataset { inner })
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PricingCapture.tree")]
    #[getter]
    fn tree(slf: &Bound<'_, Self>) -> Option<PyTreeDataset> {
        View::field(slf, |p| p.get().inner.read()?.tree.as_ref())
            .map(|inner| PyTreeDataset { inner })
    }

    fn __repr__(&self) -> PyResult<String> {
        let data = self.inner.get()?;
        if let Some(error) = &data.error {
            return Ok(format!("PricingCapture(error={error:?})"));
        }
        Ok(format!(
            "PricingCapture(paths={}, streamed_paths={}, nodes={}, events={})",
            data.paths.as_ref().map_or(0, |p| p.paths.len()),
            data.streamed_paths,
            data.tree.as_ref().map_or(0, |t| t.nodes.len()),
            data.events.len()
        ))
    }
}

wire_methods!(
    PyPricingCapture,
    View<PricingCapture>,
    "PricingCapture",
    module = "finstack_quant.models.capture._datasets"
);

py_getters!(PyPricingCapture("PricingCapture", module = "finstack_quant.models.capture._datasets") |s| {
    source -> PyResult<Option<&str>> = Ok(s.inner.get()?.source.as_deref());
    error -> PyResult<Option<&str>> = Ok(s.inner.get()?.error.as_deref());
    streamed_paths -> PyResult<usize> = Ok(s.inner.get()?.streamed_paths);
});

serde_getters!(
    PyPricingCapture(
        "PricingCapture",
        module = "finstack_quant.models.capture._datasets"
    ) | s
        | {
            events = &s.inner.get()?.events;
        }
);

#[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset")]
#[pyclass(name = "PathDataset", module = "finstack_quant.models.capture", frozen)]
pub(crate) struct PyPathDataset {
    inner: View<PathDataset>,
}

plot_accessor!(
    PyPathDataset,
    "PathDataset",
    module = "finstack_quant.models.capture._datasets"
);

wire_methods!(
    PyPathDataset,
    View<PathDataset>,
    "PathDataset",
    module = "finstack_quant.models.capture._datasets"
);
py_getters!(PyPathDataset("PathDataset", module = "finstack_quant.models.capture._datasets") |s| {
    model -> PyResult<&str> = Ok(&s.inner.get()?.model);
    basis -> PyResult<Option<&str>> = Ok(s.inner.get()?.basis.as_deref());
    currency -> PyResult<String> = Ok(s.inner.get()?.currency.to_string());
    num_paths_total -> PyResult<usize> = Ok(s.inner.get()?.num_paths_total);
    chunk_start -> PyResult<Option<usize>> = Ok(s.inner.get()?.chunk_start);
    points_per_replicate -> PyResult<Option<usize>> = Ok(s.inner.get()?.points_per_replicate);
});

py_py_getters!(PyPathDataset("PathDataset", module = "finstack_quant.models.capture._datasets") |s, py, 'py| {
    as_of -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.get()?.as_of);
});

serde_getters!(
    PyPathDataset(
        "PathDataset",
        module = "finstack_quant.models.capture._datasets"
    ) | s
        | {
            factors = &s.inner.get()?.factors;
            simulation_factors = &s.inner.get()?.simulation_factors;
            distribution = &s.inner.get()?.distribution;
            request = &s.inner.get()?.request;
            run = &s.inner.get()?.run;
            parameters = &s.inner.get()?.parameters;
            correlation = &s.inner.get()?.correlation;
        }
);

#[pymethods]
impl PyPathDataset {
    fn __repr__(&self) -> PyResult<String> {
        let data = self.inner.get()?;
        Ok(format!(
            "PathDataset(model={:?}, retained={}, num_paths_total={}, factors={})",
            data.model,
            data.paths.len(),
            data.num_paths_total,
            data.factors.len()
        ))
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.is_complete")]
    fn is_complete(&self) -> PyResult<bool> {
        Ok(self.inner.get()?.is_complete())
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.path")]
    fn path<'py>(
        &self,
        py: Python<'py>,
        #[pyo3(from_py_with = integer)] path_id: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.get()?.path(path_id))
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.to_numpy")]
    fn to_numpy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<f64>>> {
        let data = self.inner.get()?;
        let (values, _, steps) = py.detach(|| data.dense()).map_err(core_to_py)?;
        PyArray1::from_vec(py, values).reshape([data.paths.len(), steps, data.factors.len()])
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.mask")]
    fn mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<bool>>> {
        let data = self.inner.get()?;
        let (_, valid, steps) = py.detach(|| data.dense()).map_err(core_to_py)?;
        PyArray1::from_vec(py, valid).reshape([data.paths.len(), steps])
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.terminal_values")]
    #[pyo3(signature = (factor=None))]
    fn terminal_values<'py>(
        &self,
        py: Python<'py>,
        factor: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Bound<'py, PyArray1<f64>>> {
        let data = self.inner.get()?;
        let index = match factor {
            None => 0,
            Some(factor) if crate::bindings::dataframe_utils::is_bool_scalar(factor) => {
                return Err(type_error("factor index must be an int or str, not bool"));
            }
            Some(factor) => match factor.extract::<String>() {
                Ok(name) => data
                    .factors
                    .iter()
                    .position(|item| item.name == name)
                    .ok_or_else(|| key_error(name))?,
                Err(_) => factor
                    .cast::<PyInt>()?
                    .extract::<usize>()
                    .map_err(|_| index_error("factor index out of bounds"))?,
            },
        };
        if index >= data.factors.len() {
            return Err(index_error("factor index out of bounds"));
        }
        let values = py
            .detach(|| data.terminal_values(index))
            .map_err(core_to_py)?;
        Ok(PyArray1::from_vec(py, values))
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.points_table")]
    fn points_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.points_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.simulation_table")]
    fn simulation_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.simulation_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.outcomes_table")]
    fn outcomes_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.outcomes_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.statistics")]
    #[pyo3(text_signature = "($self, quantiles)")]
    fn statistics(&self, quantiles: Vec<f64>) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .get()?
                .statistics(&quantiles)
                .map_err(core_to_py)?,
        )
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.outcome_statistics")]
    fn outcome_statistics(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.outcome_statistics().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.event_counts")]
    fn event_counts(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.event_counts().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.events_table")]
    fn events_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.events_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "PathDataset.cashflows_table")]
    fn cashflows_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.cashflows_table().map_err(core_to_py)?)
    }
}

#[doc = pydoc!("finstack_quant.models.capture._datasets", "TreeDataset")]
#[pyclass(name = "TreeDataset", module = "finstack_quant.models.capture", frozen)]
pub(crate) struct PyTreeDataset {
    inner: View<TreeDataset>,
}

plot_accessor!(
    PyTreeDataset,
    "TreeDataset",
    module = "finstack_quant.models.capture._datasets"
);

wire_methods!(
    PyTreeDataset,
    View<TreeDataset>,
    "TreeDataset",
    module = "finstack_quant.models.capture._datasets"
);
py_getters!(PyTreeDataset("TreeDataset", module = "finstack_quant.models.capture._datasets") |s| {
    model -> PyResult<&str> = Ok(&s.inner.get()?.model);
    total_steps -> PyResult<usize> = Ok(s.inner.get()?.total_steps);
    start_step -> PyResult<usize> = Ok(s.inner.get()?.start_step);
    end_step -> PyResult<usize> = Ok(s.inner.get()?.end_step);
    truncated -> PyResult<bool> = Ok(s.inner.get()?.truncated);
    quantity -> PyResult<Option<f64>> = Ok(s.inner.get()?.quantity);
    currency -> PyResult<Option<&str>> = Ok(s.inner.get()?.currency.as_deref());
    root_value -> PyResult<Option<f64>> = Ok(s.inner.get()?.root_value);
    basis -> PyResult<Option<&str>> = Ok(s.inner.get()?.basis.as_deref());
    reference_price -> PyResult<Option<f64>> = Ok(s.inner.get()?.reference_price);
    settlement_discount_factor -> PyResult<Option<f64>> = Ok(s.inner.get()?.settlement_discount_factor);
    pre_settlement_pv -> PyResult<Option<f64>> = Ok(s.inner.get()?.pre_settlement_pv);
});

#[pymethods]
impl PyTreeDataset {
    fn __repr__(&self) -> PyResult<String> {
        let data = self.inner.get()?;
        Ok(format!(
            "TreeDataset(model={:?}, start_step={}, end_step={}, total_steps={}, nodes={}, edges={})",
            data.model,
            data.start_step,
            data.end_step,
            data.total_steps,
            data.nodes.len(),
            data.edges.len()
        ))
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "TreeDataset.nodes_table")]
    fn nodes_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.nodes_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "TreeDataset.edges_table")]
    fn edges_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.edges_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.capture._datasets", "TreeDataset.events_table")]
    fn events_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get()?.events_table().map_err(core_to_py)?)
    }
}

#[doc = pydoc!("finstack_quant.models.capture._datasets", "with_path_chunks")]
#[pyfunction]
pub(super) fn with_path_chunks<'py>(
    on_chunk: &Bound<'py, PyAny>,
    price: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if !on_chunk.is_callable() || !price.is_callable() {
        return Err(type_error("on_chunk and price must be callable"));
    }
    let callback = on_chunk.clone().unbind();
    finstack_quant_models::capture::with_path_chunks(
        move |inner| {
            Python::attach(|py| {
                callback
                    .bind(py)
                    .call1((PyPathDataset {
                        inner: View::Owned(Box::new(inner)),
                    },))
                    .and_then(|value| require_synchronous(&value, "on_chunk"))
                    .map_err(|error| {
                        finstack_quant_core::Error::Validation(format!("on_chunk failed: {error}"))
                    })
            })
        },
        || {
            let result = price.call0()?;
            require_synchronous(&result, "price")?;
            Ok(result)
        },
    )
}
