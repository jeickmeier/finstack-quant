//! Python bindings for `finstack_quant_models::credit::migration`.

use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::matrix_input::extract_labeled_square_matrix;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_models::credit::migration::{
    self, GeneratorMatrix, MigrationSimulator, RatingPath, RatingPaths, RatingScale,
    TransitionMatrix,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "RatingScale",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyRatingScale {
    pub(crate) inner: RatingScale,
}

impl PyRatingScale {
    fn from_inner(inner: RatingScale) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRatingScale {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.standard")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn standard() -> Self {
        Self::from_inner(RatingScale::standard())
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.standard_with_nr")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn standard_with_nr() -> Self {
        Self::from_inner(RatingScale::standard_with_nr())
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.notched")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn notched() -> Self {
        Self::from_inner(RatingScale::notched())
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.custom")]
    #[staticmethod]
    #[pyo3(signature = (labels, default_label), text_signature = "(labels, default_label)")]
    fn custom(labels: Vec<String>, default_label: Option<&str>) -> PyResult<Self> {
        RatingScale::custom(labels, default_label)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.index_of")]
    #[pyo3(text_signature = "($self, label)")]
    fn index_of(&self, label: &str) -> Option<usize> {
        self.inner.index_of(label)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.index_of_required")]
    #[pyo3(text_signature = "($self, label)")]
    fn index_of_required(&self, label: &str) -> PyResult<usize> {
        self.inner.index_of_required(label).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.label_of")]
    #[pyo3(text_signature = "($self, index)")]
    fn label_of(&self, index: usize) -> Option<String> {
        self.inner.label_of(index).map(str::to_owned)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.default_state")]
    #[pyo3(text_signature = "($self)")]
    fn default_state(&self) -> Option<usize> {
        self.inner.default_state()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.labels")]
    #[pyo3(text_signature = "($self)")]
    fn labels(&self) -> Vec<String> {
        self.inner.labels().to_vec()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingScale.__len__")]
    fn __len__(&self) -> usize {
        self.inner.n_states()
    }
}

crate::bindings::macros::serde_repr!(PyRatingScale, "RatingScale");

py_getters!(PyRatingScale("RatingScale", module = "finstack_quant.models.credit.migration") |s| {
    n_states -> usize = s.inner.n_states();
});

wire_methods!(
    PyRatingScale,
    RatingScale,
    "RatingScale",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "TransitionMatrix",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyTransitionMatrix {
    pub(crate) inner: TransitionMatrix,
}

impl PyTransitionMatrix {
    fn from_inner(inner: TransitionMatrix) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTransitionMatrix {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.__init__")]
    #[new]
    #[pyo3(text_signature = "(scale, data, horizon)")]
    fn new(scale: &PyRatingScale, data: &Bound<'_, PyAny>, horizon: f64) -> PyResult<Self> {
        let labels = scale.inner.labels();
        let data = extract_labeled_square_matrix(data, labels, labels, "data")?;
        TransitionMatrix::new(scale.inner.clone(), &data, horizon)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.from_dataframe")]
    #[staticmethod]
    #[pyo3(signature = (df, horizon, scale))]
    #[pyo3(text_signature = "(df, horizon, scale)")]
    fn from_dataframe(
        df: &Bound<'_, PyAny>,
        horizon: f64,
        scale: &PyRatingScale,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{
            LabeledSquareMatrix, extract_labeled_square_dataframe,
        };
        let LabeledSquareMatrix {
            row_labels,
            column_labels,
            data,
        } = extract_labeled_square_dataframe(df)?;
        if column_labels.is_empty() {
            return Err(value_error(
                "TransitionMatrix DataFrame cannot have zero columns",
            ));
        }
        TransitionMatrix::from_labeled(
            &row_labels,
            &column_labels,
            &data,
            horizon,
            scale.inner.clone(),
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.from_labeled")]
    #[staticmethod]
    #[pyo3(signature = (row_labels, column_labels, data, horizon, scale))]
    fn from_labeled(
        row_labels: Vec<String>,
        column_labels: Vec<String>,
        data: &Bound<'_, PyAny>,
        horizon: f64,
        scale: &PyRatingScale,
    ) -> PyResult<Self> {
        let data = extract_labeled_square_matrix(data, &row_labels, &column_labels, "data")?;
        TransitionMatrix::from_labeled(
            &row_labels,
            &column_labels,
            &data,
            horizon,
            scale.inner.clone(),
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.probability")]
    #[pyo3(signature = (from_, to))]
    fn probability(&self, from_: &str, to: &str) -> PyResult<f64> {
        self.inner.probability(from_, to).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.probability_by_index")]
    #[pyo3(signature = (from_, to))]
    fn probability_by_index(&self, from_: usize, to: usize) -> PyResult<f64> {
        self.inner
            .probability_by_index(from_, to)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.row")]
    #[pyo3(signature = (from_))]
    fn row(&self, from_: &str) -> PyResult<Vec<f64>> {
        self.inner.row(from_).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.compose")]
    #[pyo3(text_signature = "($self, other)")]
    fn compose(&self, other: &PyTransitionMatrix) -> PyResult<Self> {
        self.inner
            .compose(&other.inner)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.to_rows")]
    #[pyo3(text_signature = "($self)")]
    fn to_rows(&self) -> Vec<Vec<f64>> {
        self.inner.to_rows()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "TransitionMatrix.default_probabilities")]
    #[pyo3(text_signature = "($self)")]
    fn default_probabilities(&self) -> Option<Vec<f64>> {
        self.inner.default_probabilities()
    }
}

serde_repr!(PyTransitionMatrix, "TransitionMatrix");

py_getters!(PyTransitionMatrix("TransitionMatrix", module = "finstack_quant.models.credit.migration") |s| {
    horizon -> f64 = s.inner.horizon();
    row_correction -> Option<f64> = s.inner.row_correction();
    terminal_counts -> Option<Vec<Vec<usize>>> = s.inner.get_terminal_counts().map(<[_]>::to_vec);
    paths_per_state -> Option<usize> = s.inner.get_paths_per_state();
    seed -> Option<u64> = s.inner.get_seed();
    stream -> Option<u64> = s.inner.get_stream();
    work_budget -> Option<u64> = s.inner.get_work_budget();
    n_states -> usize = s.inner.n_states();
    scale -> PyRatingScale = PyRatingScale::from_inner(s.inner.scale().clone());
});

tabular_methods!(
    PyTransitionMatrix,
    "TransitionMatrix",
    module = "finstack_quant.models.credit.migration",
    table = to_table,
    unnamed_index = "from_state"
);
wire_methods!(
    PyTransitionMatrix,
    TransitionMatrix,
    "TransitionMatrix",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "GeneratorMatrix",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyGeneratorMatrix {
    pub(crate) inner: GeneratorMatrix,
}

impl PyGeneratorMatrix {
    fn from_inner(inner: GeneratorMatrix) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyGeneratorMatrix {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix.__init__")]
    #[new]
    #[pyo3(text_signature = "(scale, data)")]
    fn new(scale: &PyRatingScale, data: &Bound<'_, PyAny>) -> PyResult<Self> {
        let labels = scale.inner.labels();
        let data = extract_labeled_square_matrix(data, labels, labels, "data")?;
        GeneratorMatrix::new(scale.inner.clone(), &data)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix.from_transition_matrix")]
    #[staticmethod]
    #[pyo3(text_signature = "(p, mode, max_correction, max_residual)")]
    fn from_transition_matrix(
        py: Python<'_>,
        p: &PyTransitionMatrix,
        mode: &str,
        max_correction: f64,
        max_residual: f64,
    ) -> PyResult<Self> {
        let mode = finstack_quant_core::wire::serde_parse(mode).map_err(core_to_py)?;
        py.detach(|| {
            GeneratorMatrix::from_transition_matrix(&p.inner, mode, max_correction, max_residual)
        })
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix.intensity")]
    #[pyo3(signature = (from_, to))]
    fn intensity(&self, from_: &str, to: &str) -> PyResult<f64> {
        self.inner.intensity(from_, to).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix.exit_rate")]
    #[pyo3(text_signature = "($self, state)")]
    fn exit_rate(&self, state: &str) -> PyResult<f64> {
        self.inner.exit_rate(state).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "GeneratorMatrix.to_rows")]
    #[pyo3(text_signature = "($self)")]
    fn to_rows(&self) -> Vec<Vec<f64>> {
        self.inner.to_rows()
    }
}

serde_repr!(PyGeneratorMatrix, "GeneratorMatrix");

py_getters!(PyGeneratorMatrix("GeneratorMatrix", module = "finstack_quant.models.credit.migration") |s| {
    n_states -> usize = s.inner.n_states();
    scale -> PyRatingScale = PyRatingScale::from_inner(s.inner.scale().clone());
    mode -> Option<String> = s.inner.get_mode().map(|mode| mode.as_str().to_owned());
    source_horizon -> Option<f64> = s.inner.get_source_horizon();
    max_correction -> Option<f64> = s.inner.get_max_correction();
    max_residual -> Option<f64> = s.inner.get_max_residual();
    correction -> Option<f64> = s.inner.get_correction();
    residual -> Option<f64> = s.inner.get_residual();
    removed_mass -> Option<f64> = s.inner.get_removed_mass();
    projection_correction -> Option<f64> = s.inner.get_projection_correction();
});

tabular_methods!(
    PyGeneratorMatrix,
    "GeneratorMatrix",
    module = "finstack_quant.models.credit.migration",
    table = to_table,
    unnamed_index = "from_state"
);
wire_methods!(
    PyGeneratorMatrix,
    GeneratorMatrix,
    "GeneratorMatrix",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "RatingPath",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyRatingPath {
    pub(crate) inner: RatingPath,
}

impl PyRatingPath {
    fn from_inner(inner: RatingPath) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRatingPath {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.state_at")]
    #[pyo3(text_signature = "($self, t)")]
    fn state_at(&self, t: f64) -> PyResult<usize> {
        self.inner.state_at(t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.label_at")]
    #[pyo3(text_signature = "($self, t)")]
    fn label_at(&self, t: f64) -> PyResult<String> {
        self.inner
            .label_at(t)
            .map(str::to_owned)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.defaulted")]
    #[pyo3(text_signature = "($self)")]
    fn defaulted(&self) -> bool {
        self.inner.defaulted()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.default_time")]
    #[pyo3(text_signature = "($self)")]
    fn default_time(&self) -> Option<f64> {
        self.inner.default_time()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.n_transitions")]
    #[pyo3(text_signature = "($self)")]
    fn n_transitions(&self) -> usize {
        self.inner.n_transitions()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPath.transitions")]
    #[pyo3(text_signature = "($self)")]
    fn transitions(&self) -> Vec<(f64, usize)> {
        self.inner.transitions().to_vec()
    }
}

serde_repr!(PyRatingPath, "RatingPath");

py_getters!(PyRatingPath("RatingPath", module = "finstack_quant.models.credit.migration") |s| {
    horizon -> f64 = s.inner.horizon();
    scale -> PyRatingScale = PyRatingScale::from_inner(s.inner.scale().clone());
});

wire_methods!(
    PyRatingPath,
    RatingPath,
    "RatingPath",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPaths")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "RatingPaths",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyRatingPaths {
    pub(crate) inner: RatingPaths,
}

#[pymethods]
impl PyRatingPaths {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPaths.__len__")]
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "RatingPaths.__getitem__")]
    fn __getitem__(&self, index: isize) -> PyResult<PyRatingPath> {
        let len = isize::try_from(self.inner.len())
            .map_err(|_| crate::errors::index_error("path count exceeds isize range"))?;
        let resolved = if index < 0 {
            index.checked_add(len)
        } else {
            Some(index)
        };
        let Some(resolved) = resolved.filter(|&i| i >= 0 && i < len) else {
            return Err(crate::errors::index_error(format!(
                "path index {index} out of range for {len} paths"
            )));
        };
        Ok(PyRatingPath::from_inner(
            self.inner[resolved as usize].clone(),
        ))
    }

    fn __repr__(&self) -> String {
        format!(
            "RatingPaths(n_paths={}, default_frequency={:?})",
            self.inner.len(),
            self.inner.default_frequency()
        )
    }
}

py_getters!(PyRatingPaths("RatingPaths", module = "finstack_quant.models.credit.migration") |s| {
    paths -> Vec<PyRatingPath> = s
        .inner
        .paths()
        .iter()
        .cloned()
        .map(PyRatingPath::from_inner)
        .collect();
    default_frequency -> Option<f64> = s.inner.default_frequency();
});

tabular_methods!(
    PyRatingPaths,
    "RatingPaths",
    module = "finstack_quant.models.credit.migration",
    table = to_table
);
wire_methods!(
    PyRatingPaths,
    RatingPaths,
    "RatingPaths",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "MigrationSimulator")]
#[pyclass(
    module = "finstack_quant.models.credit.migration",
    name = "MigrationSimulator",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMigrationSimulator {
    pub(crate) inner: MigrationSimulator,
}

impl PyMigrationSimulator {
    fn from_inner(inner: MigrationSimulator) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyMigrationSimulator {
    #[doc = pydoc!("finstack_quant.models.credit.migration", "MigrationSimulator.__init__")]
    #[new]
    #[pyo3(text_signature = "(generator, horizon)")]
    fn new(generator: &PyGeneratorMatrix, horizon: f64) -> PyResult<Self> {
        MigrationSimulator::new(generator.inner.clone(), horizon)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "MigrationSimulator.simulate")]
    #[pyo3(text_signature = "($self, initial_state, n_paths, seed, stream, work_budget)")]
    fn simulate(
        &self,
        py: Python<'_>,
        initial_state: usize,
        n_paths: usize,
        seed: u64,
        stream: u64,
        work_budget: u64,
    ) -> PyResult<PyRatingPaths> {
        let paths = py
            .detach(|| {
                self.inner
                    .simulate(initial_state, n_paths, seed, stream, work_budget)
            })
            .map_err(core_to_py)?;
        Ok(PyRatingPaths { inner: paths })
    }

    #[doc = pydoc!("finstack_quant.models.credit.migration", "MigrationSimulator.simulated_transition_matrix")]
    #[pyo3(text_signature = "($self, n_paths_per_state, seed, stream, work_budget)")]
    fn simulated_transition_matrix(
        &self,
        py: Python<'_>,
        n_paths_per_state: usize,
        seed: u64,
        stream: u64,
        work_budget: u64,
    ) -> PyResult<PyTransitionMatrix> {
        let matrix = py.detach(|| {
            self.inner
                .simulated_transition_matrix(n_paths_per_state, seed, stream, work_budget)
        });
        matrix
            .map(PyTransitionMatrix::from_inner)
            .map_err(core_to_py)
    }
}

serde_repr!(PyMigrationSimulator, "MigrationSimulator");

py_getters!(PyMigrationSimulator("MigrationSimulator", module = "finstack_quant.models.credit.migration") |s| {
    horizon -> f64 = s.inner.horizon();
    generator -> PyGeneratorMatrix = PyGeneratorMatrix::from_inner(s.inner.generator().clone());
});

wire_methods!(
    PyMigrationSimulator,
    MigrationSimulator,
    "MigrationSimulator",
    module = "finstack_quant.models.credit.migration"
);

#[doc = pydoc!("finstack_quant.models.credit.migration", "project")]
#[pyfunction]
#[pyo3(text_signature = "(generator, t)")]
fn project(py: Python<'_>, generator: &PyGeneratorMatrix, t: f64) -> PyResult<PyTransitionMatrix> {
    py.detach(|| migration::project(&generator.inner, t))
        .map(PyTransitionMatrix::from_inner)
        .map_err(core_to_py)
}

pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "migration",
        pydoc!("finstack_quant.models.credit.migration", "__module__"),
        &[
            "GeneratorMatrix",
            "MigrationSimulator",
            "RatingPath",
            "RatingPaths",
            "RatingScale",
            "TransitionMatrix",
            "project",
        ],
        |m| {
            m.add_class::<PyRatingScale>()?;
            m.add_class::<PyTransitionMatrix>()?;
            m.add_class::<PyGeneratorMatrix>()?;
            m.add_class::<PyRatingPath>()?;
            m.add_class::<PyRatingPaths>()?;
            m.add_class::<PyMigrationSimulator>()?;
            m.add_function(wrap_pyfunction!(project, m)?)?;
            Ok(())
        },
    )
}
