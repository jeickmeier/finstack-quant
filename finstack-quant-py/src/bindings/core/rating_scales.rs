//! Python bindings for [`finstack_quant_core::rating_scales`].
//!
//! Exposes the caller-supplied credit rating-scale registry, its entries,
//! scorecard scales and their bands. No scale is embedded and nothing falls
//! back to a default; the classes mirror the Rust types one-for-one and all
//! classification and lookup logic stays in Rust.
//!
//! The four comparison slots return `false` immediately for foreign Python
//! types. PyO3's generated `eq` slot would return `NotImplemented` and allow
//! the foreign operand to supply a reflected comparison.

use super::config::PyFinstackConfig;
use crate::bindings::dataframe_utils::{integer, real};
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::{core_to_py, index_error};
use finstack_quant_core::rating_scales::{
    RATING_SCALES_EXTENSION_KEY, RatingLevel, RatingScaleEntry, RatingScaleRegistry,
    ScorecardScale, registry_from_config,
};
use pyo3::prelude::*;
use pyo3::types::{PyIterator, PyList, PyModule};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingLevel")]
#[pyclass(
    module = "finstack_quant.core.rating_scales",
    name = "RatingLevel",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyRatingLevel {
    /// Underlying Rust rating level.
    pub(crate) inner: RatingLevel,
}

impl PyRatingLevel {
    /// Build a Python wrapper from a Rust [`RatingLevel`].
    pub(crate) fn from_inner(inner: RatingLevel) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRatingLevel {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingLevel.__init__")]
    #[new]
    #[pyo3(text_signature = "(name, score, min_score)")]
    fn new(
        name: String,
        #[pyo3(from_py_with = real)] score: f64,
        #[pyo3(from_py_with = real)] min_score: f64,
    ) -> PyResult<Self> {
        RatingLevel::new(name, score, min_score)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyRef<'_, PyRatingLevel>>()
            .map(|rhs| self.inner == rhs.inner)
            .unwrap_or(false)
    }
}

serde_repr!(PyRatingLevel, "RatingLevel");

py_getters!(PyRatingLevel("RatingLevel", module = "finstack_quant.core.rating_scales") |s| {
    name -> &str = s.inner.get_name();
    score -> f64 = s.inner.get_score();
    min_score -> f64 = s.inner.get_min_score();
});

wire_methods!(
    PyRatingLevel,
    RatingLevel,
    "RatingLevel",
    module = "finstack_quant.core.rating_scales"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "ScorecardScale")]
#[pyclass(
    module = "finstack_quant.core.rating_scales",
    name = "ScorecardScale",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyScorecardScale {
    /// Underlying Rust scorecard scale.
    pub(crate) inner: ScorecardScale,
}

impl PyScorecardScale {
    /// Build a Python wrapper from a Rust [`ScorecardScale`].
    pub(crate) fn from_inner(inner: ScorecardScale) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyScorecardScale {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "ScorecardScale.__init__")]
    #[new]
    #[pyo3(signature = (scale_name, ratings, description = None))]
    #[pyo3(text_signature = "(scale_name, ratings, description=None)")]
    fn new(
        scale_name: String,
        ratings: Vec<PyRef<'_, PyRatingLevel>>,
        description: Option<String>,
    ) -> PyResult<Self> {
        let levels: Vec<RatingLevel> = ratings.iter().map(|r| r.inner.clone()).collect();
        ScorecardScale::new(scale_name, levels, description)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "ScorecardScale.classify")]
    #[pyo3(text_signature = "($self, score)")]
    fn classify(&self, #[pyo3(from_py_with = real)] score: f64) -> PyResult<PyRatingLevel> {
        self.inner
            .classify(score)
            .map(|level| PyRatingLevel::from_inner(level.clone()))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "ScorecardScale.level_position")]
    #[pyo3(text_signature = "($self, label)")]
    fn level_position(&self, label: &str) -> PyResult<usize> {
        self.inner.level_position(label).map_err(core_to_py)
    }

    fn __len__(&self) -> usize {
        self.inner.get_ratings().len()
    }

    fn __getitem__(&self, #[pyo3(from_py_with = integer)] index: isize) -> PyResult<PyRatingLevel> {
        let len = self.inner.get_ratings().len() as isize;
        let resolved = if index < 0 { index + len } else { index };
        if resolved < 0 || resolved >= len {
            return Err(index_error("ScorecardScale index out of range"));
        }
        Ok(PyRatingLevel::from_inner(
            self.inner.get_ratings()[resolved as usize].clone(),
        ))
    }

    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        let levels = PyList::new(py, self.ratings())?;
        levels.into_any().try_iter()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyRef<'_, PyScorecardScale>>()
            .is_ok_and(|rhs| self.inner == rhs.inner)
    }
}

serde_repr!(PyScorecardScale, "ScorecardScale");

py_getters!(PyScorecardScale("ScorecardScale", module = "finstack_quant.core.rating_scales") |s| {
    scale_name -> &str = s.inner.get_scale_name();
    description -> Option<&str> = s.inner.get_description();
    ratings -> Vec<PyRatingLevel> = s
        .inner
        .get_ratings()
        .iter()
        .cloned()
        .map(PyRatingLevel::from_inner)
        .collect();
});

impl PyScorecardScale {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(&self.inner.to_table())
    }
}

tabular_methods!(
    PyScorecardScale,
    "ScorecardScale",
    module = "finstack_quant.core.rating_scales"
);
wire_methods!(
    PyScorecardScale,
    ScorecardScale,
    "ScorecardScale",
    module = "finstack_quant.core.rating_scales"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleEntry")]
#[pyclass(
    module = "finstack_quant.core.rating_scales",
    name = "RatingScaleEntry",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyRatingScaleEntry {
    /// Underlying Rust entry.
    pub(crate) inner: RatingScaleEntry,
}

#[pymethods]
impl PyRatingScaleEntry {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleEntry.__init__")]
    #[new]
    #[pyo3(text_signature = "(id, source, scale)")]
    fn new(id: String, source: String, scale: PyRef<'_, PyScorecardScale>) -> PyResult<Self> {
        RatingScaleEntry::new(id, source, scale.inner.clone())
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyRef<'_, PyRatingScaleEntry>>()
            .map(|rhs| self.inner == rhs.inner)
            .unwrap_or(false)
    }
}

serde_repr!(PyRatingScaleEntry, "RatingScaleEntry");

py_getters!(PyRatingScaleEntry("RatingScaleEntry", module = "finstack_quant.core.rating_scales") |s| {
    id -> &str = s.inner.get_id();
    source -> &str = s.inner.get_source();
    scale -> PyScorecardScale = PyScorecardScale::from_inner(s.inner.get_scale().clone());
});

wire_methods!(
    PyRatingScaleEntry,
    RatingScaleEntry,
    "RatingScaleEntry",
    module = "finstack_quant.core.rating_scales"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry")]
#[pyclass(
    module = "finstack_quant.core.rating_scales",
    name = "RatingScaleRegistry",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyRatingScaleRegistry {
    /// Underlying Rust registry.
    pub(crate) inner: RatingScaleRegistry,
}

impl PyRatingScaleRegistry {
    /// Build a Python wrapper from a Rust [`RatingScaleRegistry`].
    pub(crate) fn from_inner(inner: RatingScaleRegistry) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRatingScaleRegistry {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry.__init__")]
    #[new]
    #[pyo3(text_signature = "(rating_scales)")]
    fn new(rating_scales: Vec<PyRef<'_, PyRatingScaleEntry>>) -> PyResult<Self> {
        RatingScaleRegistry::new(rating_scales.iter().map(|e| e.inner.clone()).collect())
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry.scale_ids")]
    #[pyo3(text_signature = "($self)")]
    fn scale_ids(&self) -> Vec<String> {
        self.inner
            .scale_ids()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry.is_known_rating_scale")]
    #[pyo3(text_signature = "($self, id)")]
    fn is_known_rating_scale(&self, id: &str) -> bool {
        self.inner.is_known_rating_scale(id)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry.entry")]
    #[pyo3(text_signature = "($self, id)")]
    fn entry(&self, id: &str) -> PyResult<PyRatingScaleEntry> {
        self.inner
            .entry(id)
            .map(|inner| PyRatingScaleEntry {
                inner: inner.clone(),
            })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "RatingScaleRegistry.rating_scale")]
    #[pyo3(text_signature = "($self, id)")]
    fn rating_scale(&self, id: &str) -> PyResult<PyScorecardScale> {
        self.inner
            .rating_scale(id)
            .map(|scale| PyScorecardScale::from_inner(scale.clone()))
            .map_err(core_to_py)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyRef<'_, PyRatingScaleRegistry>>()
            .is_ok_and(|rhs| self.inner == rhs.inner)
    }
}

serde_repr!(PyRatingScaleRegistry, "RatingScaleRegistry");

py_getters!(PyRatingScaleRegistry("RatingScaleRegistry", module = "finstack_quant.core.rating_scales") |s| {
    rating_scales -> Vec<PyRatingScaleEntry> = s
        .inner
        .get_rating_scales()
        .iter()
        .cloned()
        .map(|inner| PyRatingScaleEntry { inner })
        .collect();
});

wire_methods!(
    PyRatingScaleRegistry,
    RatingScaleRegistry,
    "RatingScaleRegistry",
    module = "finstack_quant.core.rating_scales"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "registry_from_config")]
#[pyfunction]
#[pyo3(name = "registry_from_config", text_signature = "(config)")]
fn py_registry_from_config(config: PyRef<'_, PyFinstackConfig>) -> PyResult<PyRatingScaleRegistry> {
    registry_from_config(&config.inner)
        .map(PyRatingScaleRegistry::from_inner)
        .map_err(core_to_py)
}

/// Build the `finstack_quant.core.rating_scales` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "rating_scales")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.rating_scales", "__module__"),
    )?;

    m.add_class::<PyRatingLevel>()?;
    m.add_class::<PyScorecardScale>()?;
    m.add_class::<PyRatingScaleEntry>()?;
    m.add_class::<PyRatingScaleRegistry>()?;

    m.add_function(wrap_pyfunction!(py_registry_from_config, &m)?)?;

    // Surface the extension key as the single Python entry point.
    m.add("RATING_SCALES_EXTENSION_KEY", RATING_SCALES_EXTENSION_KEY)?;

    let all = PyList::new(
        py,
        [
            "RATING_SCALES_EXTENSION_KEY",
            "RatingLevel",
            "RatingScaleEntry",
            "RatingScaleRegistry",
            "ScorecardScale",
            "registry_from_config",
        ],
    )?;
    m.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
