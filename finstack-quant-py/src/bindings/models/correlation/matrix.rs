//! Portfolio loss simulation, correlated Bernoulli, and correlation matrix Python bindings.

use super::copula::PyCopulaSpec;
use super::recovery::PyRecoverySpec;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::integer;
use crate::bindings::macros::{plot_accessor, py_getters, tabular_methods, wire_methods};
use crate::bindings::matrix_input::extract_flat_or_square_matrix;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, correlation_to_py};
use pyo3::prelude::*;
use pyo3::types::PyType;

use finstack_quant_core::math::linalg;
use finstack_quant_core::math::probability::{self, CorrelatedBernoulli};
use finstack_quant_models::correlation::CreditExposure;
use finstack_quant_models::correlation::{
    self as corr, PortfolioLossConfig, PortfolioLossResult, TrancheLossStatistics,
};

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli")]
#[pyclass(
    name = "CorrelatedBernoulli",
    module = "finstack_quant.models.correlation",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyCorrelatedBernoulli {
    /// Inner Rust struct.
    pub(crate) inner: CorrelatedBernoulli,
}

#[pymethods]
impl PyCorrelatedBernoulli {
    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.__init__")]
    #[new]
    #[pyo3(signature = (p1, p2, correlation))]
    fn new(p1: f64, p2: f64, correlation: Option<f64>) -> PyResult<Self> {
        Ok(Self {
            inner: CorrelatedBernoulli::new(p1, p2, correlation).map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> (Bound<'py, PyType>, (f64, f64, Option<f64>)) {
        (
            py.get_type::<Self>(),
            (
                self.inner.get_p1(),
                self.inner.get_p2(),
                self.inner.get_correlation(),
            ),
        )
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_joint")]
    fn get_joint(&self) -> (f64, f64, f64, f64) {
        self.inner.get_joint()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p2_given_x1")]
    fn get_p2_given_x1(&self) -> PyResult<Option<f64>> {
        self.inner.get_p2_given_x1().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p1_given_x2")]
    fn get_p1_given_x2(&self) -> PyResult<Option<f64>> {
        self.inner.get_p1_given_x2().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.sample")]
    #[pyo3(text_signature = "($self, u)")]
    fn sample(&self, u: f64) -> PyResult<(u8, u8)> {
        self.inner.sample(u).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p1")]
    fn get_p1(&self) -> f64 {
        self.inner.get_p1()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p2")]
    fn get_p2(&self) -> f64 {
        self.inner.get_p2()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_correlation")]
    fn get_correlation(&self) -> Option<f64> {
        self.inner.get_correlation()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p11")]
    fn get_p11(&self) -> f64 {
        self.inner.get_p11()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p10")]
    fn get_p10(&self) -> f64 {
        self.inner.get_p10()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p01")]
    fn get_p01(&self) -> f64 {
        self.inner.get_p01()
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CorrelatedBernoulli.get_p00")]
    fn get_p00(&self) -> f64 {
        self.inner.get_p00()
    }

    fn __repr__(&self) -> String {
        let correlation = self
            .inner
            .get_correlation()
            .map_or_else(|| "None".to_string(), |rho| rho.to_string());
        format!(
            "CorrelatedBernoulli(p1={}, p2={}, correlation={correlation})",
            self.inner.get_p1(),
            self.inner.get_p2(),
        )
    }
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "CreditExposure")]
#[pyclass(
    name = "CreditExposure",
    module = "finstack_quant.models.correlation",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyCreditExposure {
    inner: CreditExposure,
}

#[pymethods]
impl PyCreditExposure {
    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CreditExposure.__init__")]
    #[new]
    #[pyo3(signature = (id, notional, default_probability, lgd, factor_loadings))]
    fn new(
        id: String,
        notional: f64,
        default_probability: f64,
        lgd: Option<f64>,
        factor_loadings: Vec<f64>,
    ) -> PyResult<Self> {
        let inner = CreditExposure {
            id,
            notional,
            default_probability,
            lgd,
            factor_loadings,
        };
        inner.validate_finite().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "CreditExposure.one_factor")]
    #[staticmethod]
    #[pyo3(signature = (id, notional, default_probability, lgd, asset_correlation))]
    fn one_factor(
        id: String,
        notional: f64,
        default_probability: f64,
        lgd: Option<f64>,
        asset_correlation: f64,
    ) -> PyResult<Self> {
        let inner =
            CreditExposure::one_factor(id, notional, default_probability, lgd, asset_correlation)
                .map_err(core_to_py)?;
        inner.validate_finite().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::serde_repr!(PyCreditExposure, "CreditExposure");

py_getters!(PyCreditExposure("CreditExposure", module = "finstack_quant.models.correlation._matrix") |s| {
    id -> String = s.inner.id.clone();
    notional -> f64 = s.inner.notional;
    default_probability -> f64 = s.inner.default_probability;
    lgd -> Option<f64> = s.inner.lgd;
    factor_loadings -> Vec<f64> = s.inner.factor_loadings.clone();
});

wire_methods!(
    PyCreditExposure,
    CreditExposure,
    "CreditExposure",
    module = "finstack_quant.models.correlation._matrix"
);

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossConfig")]
#[pyclass(
    name = "PortfolioLossConfig",
    module = "finstack_quant.models.correlation",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyPortfolioLossConfig {
    inner: PortfolioLossConfig,
}

#[pymethods]
impl PyPortfolioLossConfig {
    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossConfig.__init__")]
    #[new]
    #[pyo3(signature = (num_paths, seed, confidence, copula, recovery_factor_index=None))]
    #[pyo3(text_signature = "(num_paths, seed, confidence, copula, recovery_factor_index=None)")]
    fn new(
        #[pyo3(from_py_with = integer)] num_paths: usize,
        #[pyo3(from_py_with = integer)] seed: u64,
        confidence: f64,
        copula: PyCopulaSpec,
        #[pyo3(from_py_with = integer)] recovery_factor_index: Option<usize>,
    ) -> PyResult<Self> {
        let inner = PortfolioLossConfig {
            num_paths,
            seed,
            confidence,
            copula: copula.inner,
            recovery_factor_index,
        };
        inner.validate_finite().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::serde_repr!(PyPortfolioLossConfig, "PortfolioLossConfig");

py_getters!(PyPortfolioLossConfig("PortfolioLossConfig", module = "finstack_quant.models.correlation._matrix") |s| {
    num_paths -> usize = s.inner.num_paths;
    seed -> u64 = s.inner.seed;
    confidence -> f64 = s.inner.confidence;
    copula -> PyCopulaSpec = PyCopulaSpec::from_inner(s.inner.copula.clone());
    recovery_factor_index -> Option<usize> = s.inner.recovery_factor_index;
});

wire_methods!(
    PyPortfolioLossConfig,
    PortfolioLossConfig,
    "PortfolioLossConfig",
    module = "finstack_quant.models.correlation._matrix"
);

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossResult")]
#[pyclass(
    name = "PortfolioLossResult",
    module = "finstack_quant.models.correlation",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyPortfolioLossResult {
    inner: PortfolioLossResult,
}

#[pymethods]
impl PyPortfolioLossResult {
    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossResult.from_losses")]
    #[staticmethod]
    #[pyo3(text_signature = "(losses, confidence)")]
    fn from_losses(py: Python<'_>, losses: Vec<f64>, confidence: f64) -> PyResult<Self> {
        py.detach(|| PortfolioLossResult::from_losses(losses, confidence))
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossResult.tranche_loss_statistics")]
    #[pyo3(text_signature = "(attach_pct, detach_pct, pool_notional)")]
    fn tranche_loss_statistics(
        slf: &Bound<'_, Self>,
        attach_pct: f64,
        detach_pct: f64,
        pool_notional: f64,
    ) -> PyResult<PyTrancheLossStatistics> {
        let result = &slf.get().inner;
        let inner = slf
            .py()
            .detach(|| result.tranche_loss_statistics(attach_pct, detach_pct, pool_notional))
            .map_err(core_to_py)?;
        Ok(PyTrancheLossStatistics {
            inner,
            source: slf.clone().unbind(),
            terms: (attach_pct, detach_pct, pool_notional),
        })
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "PortfolioLossResult.to_summary_table")]
    fn to_summary_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_summary_table().map_err(core_to_py)?)
    }
}

crate::bindings::macros::serde_repr!(PyPortfolioLossResult, "PortfolioLossResult");

py_getters!(PyPortfolioLossResult("PortfolioLossResult", module = "finstack_quant.models.correlation._matrix") |s| {
    losses -> Vec<f64> = s.inner.get_losses().to_vec();
    expected_loss -> f64 = s.inner.get_expected_loss();
    var -> f64 = s.inner.get_var();
    expected_shortfall -> f64 = s.inner.get_expected_shortfall();
    confidence -> f64 = s.inner.get_confidence();
});

tabular_methods!(
    PyPortfolioLossResult,
    "PortfolioLossResult",
    module = "finstack_quant.models.correlation._matrix",
    table = to_table
);
plot_accessor!(
    PyPortfolioLossResult,
    "PortfolioLossResult",
    module = "finstack_quant.models.correlation._matrix"
);

wire_methods!(
    PyPortfolioLossResult,
    PortfolioLossResult,
    "PortfolioLossResult",
    module = "finstack_quant.models.correlation._matrix"
);

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "TrancheLossStatistics")]
#[pyclass(
    name = "TrancheLossStatistics",
    module = "finstack_quant.models.correlation",
    frozen
)]
#[derive(Debug)]
pub struct PyTrancheLossStatistics {
    inner: TrancheLossStatistics,
    // Replay the checked calculation from the shared sample. Rounded output
    // fractions cannot recover the original percentage-point boundaries.
    source: Py<PyPortfolioLossResult>,
    terms: (f64, f64, f64),
}

crate::bindings::macros::serde_repr!(PyTrancheLossStatistics, "TrancheLossStatistics");

py_getters!(PyTrancheLossStatistics("TrancheLossStatistics", module = "finstack_quant.models.correlation._matrix") |s| {
    attachment -> f64 = s.inner.attachment;
    detachment -> f64 = s.inner.detachment;
    tranche_notional -> f64 = s.inner.tranche_notional;
    expected_loss_fraction -> f64 = s.inner.expected_loss_fraction;
    expected_loss_amount -> f64 = s.inner.expected_loss_amount;
    var_fraction -> f64 = s.inner.var_fraction;
    var_amount -> f64 = s.inner.var_amount;
    expected_shortfall_fraction -> f64 = s.inner.expected_shortfall_fraction;
    expected_shortfall_amount -> f64 = s.inner.expected_shortfall_amount;
    prob_attachment_breached -> f64 = s.inner.prob_attachment_breached;
    prob_full_writedown -> f64 = s.inner.prob_full_writedown;
});

tabular_methods!(
    PyTrancheLossStatistics,
    "TrancheLossStatistics",
    module = "finstack_quant.models.correlation._matrix",
    table = to_table
);
#[pymethods]
impl PyTrancheLossStatistics {
    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "TrancheLossStatistics.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (f64, f64, f64))> {
        let compute = self.source.bind(py).getattr("tranche_loss_statistics")?;
        Ok((compute, self.terms))
    }

    #[doc = pydoc!("finstack_quant.models.correlation._matrix", "TrancheLossStatistics.to_json")]
    fn to_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner))
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))
    }
}

/// Read exposures from a ``list[CreditExposure]`` or a ``pandas.DataFrame``.
///
/// A DataFrame's columns are the ``CreditExposure`` serde field names
/// (``id``, ``notional``, ``default_probability``, ``lgd`` and
/// ``factor_loadings`` holding one list per name); each record is
/// deserialized through the Rust type.
fn extract_exposures(exposures: &Bound<'_, PyAny>) -> PyResult<Vec<CreditExposure>> {
    if let Ok(typed) = exposures.extract::<Vec<PyCreditExposure>>() {
        return Ok(typed.into_iter().map(|exposure| exposure.inner).collect());
    }
    let py = exposures.py();
    if let Some(records) = crate::bindings::dataframe_utils::table_to_py_records(py, exposures)? {
        return crate::bindings::json_bridge::py_to_serde(py, &records, "exposures");
    }
    Err(crate::errors::type_error(
        "exposures must be a list of CreditExposure or a pandas DataFrame, Polars DataFrame, or Arrow table with columns id, notional, default_probability, lgd and factor_loadings",
    ))
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "simulate_portfolio_loss")]
#[pyfunction]
#[pyo3(signature = (exposures, config, recovery=None))]
#[pyo3(text_signature = "(exposures, config, recovery=None)")]
pub(super) fn simulate_portfolio_loss(
    py: Python<'_>,
    exposures: &Bound<'_, PyAny>,
    config: PyPortfolioLossConfig,
    recovery: Option<PyRecoverySpec>,
) -> PyResult<PyPortfolioLossResult> {
    let exposures = extract_exposures(exposures)?;
    let recovery = recovery.map(|spec| spec.inner);
    py.detach(|| corr::simulate_portfolio_loss(&exposures, &config.inner, recovery.as_ref()))
        .map(|inner| PyPortfolioLossResult { inner })
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "correlation_bounds")]
#[pyfunction]
#[pyo3(text_signature = "(p1, p2)")]
pub(super) fn correlation_bounds(p1: f64, p2: f64) -> PyResult<Option<(f64, f64)>> {
    probability::correlation_bounds(p1, p2).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "validate_correlation_matrix")]
#[pyfunction]
#[pyo3(text_signature = "(matrix, n, pivot_tolerance)")]
pub(super) fn validate_correlation_matrix(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
    n: usize,
    pivot_tolerance: f64,
) -> PyResult<()> {
    let matrix = extract_flat_or_square_matrix(py, matrix, n, "matrix")?;
    py.detach(|| linalg::validate_correlation_matrix(&matrix, n, pivot_tolerance))
        .map_err(|err| correlation_to_py(corr::Error::from(err)))
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "nearest_correlation")]
#[pyfunction]
#[pyo3(text_signature = "(matrix, n, options)")]
pub(super) fn nearest_correlation(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
    n: usize,
    options: &Bound<'_, pyo3::types::PyMapping>,
) -> PyResult<Vec<Vec<f64>>> {
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::types::{PyBool, PyMappingMethods};
    let matrix = extract_flat_or_square_matrix(py, matrix, n, "matrix")?;
    if options.len()? != 6 {
        return Err(PyValueError::new_err(
            "expected exactly six nearest-correlation controls",
        ));
    }
    let field = |key: &str| -> PyResult<Bound<'_, PyAny>> {
        if !options.contains(key)? {
            return Err(PyValueError::new_err(format!(
                "missing nearest-correlation option {key}"
            )));
        }
        let val = options.get_item(key)?;
        if val.is_instance_of::<PyBool>() {
            return Err(PyTypeError::new_err(format!(
                "{key} must be numeric, not bool"
            )));
        }
        Ok(val)
    };
    let opts = linalg::NearestCorrelationOpts::new(
        field("tolerance")?.extract()?,
        field("max_iterations")?.extract()?,
        field("eigen_epsilon")?.extract()?,
        field("eigen_max_iterations")?.extract()?,
        field("pivot_tolerance")?.extract()?,
        field("max_distance")?.extract()?,
    )
    .map_err(|err| correlation_to_py(err.into()))?;
    let flat = py
        .detach(|| linalg::nearest_correlation(&matrix, n, opts))
        .map_err(|err| correlation_to_py(corr::Error::from(err)))?;
    rows(&flat, n)
}

/// The rows of a flat row-major `n x n` matrix (core `unflatten_square`).
fn rows(flat: &[f64], n: usize) -> PyResult<Vec<Vec<f64>>> {
    finstack_quant_core::math::linalg::unflatten_square(flat, n)
        .map_err(|err| crate::errors::core_to_py(finstack_quant_core::Error::from(err)))
}

#[doc = pydoc!("finstack_quant.models.correlation._matrix", "cholesky_psd")]
#[pyfunction]
#[pyo3(text_signature = "(matrix, n, pivot_tolerance)")]
pub(super) fn cholesky_psd(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
    n: usize,
    pivot_tolerance: f64,
) -> PyResult<Vec<Vec<f64>>> {
    let matrix = extract_flat_or_square_matrix(py, matrix, n, "matrix")?;
    let flat = py
        .detach(|| {
            finstack_quant_core::math::linalg::cholesky_psd(&matrix, n, pivot_tolerance)
                .map(|f| f.get_factor().to_vec())
        })
        .map_err(|e| correlation_to_py(corr::Error::from(e)))?;
    rows(&flat, n)
}
