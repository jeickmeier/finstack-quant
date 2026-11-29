//! Dated credit context inputs, result evidence and tabular presentation.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
use crate::bindings::module_utils::fields_from_py;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis as native;
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyModule};

#[pyclass(
    name = "CreditContextSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec")]
#[derive(Clone)]
pub(super) struct PyCreditContextSpec {
    pub(super) inner: native::CreditContextSpec,
}

crate::bindings::macros::serde_repr!(PyCreditContextSpec, "CreditContextSpec");

crate::bindings::macros::py_getters!(PyCreditContextSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.borrowing_id")]
    borrowing_id -> String = s.inner.borrowing_id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.run_id")]
    run_id -> String = s.inner.run_id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.currency")]
    currency -> crate::bindings::core::currency::PyCurrency = crate::bindings::core::currency::PyCurrency::from_inner(s.inner.currency);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.periods")]
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.measures")]
    measures -> PyResult<Vec<String>> = s.inner.measures.iter().map(crate::bindings::extract::label).collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.cfads_node")]
    cfads_node -> Option<String> = s.inner.cfads_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.earnings_node")]
    earnings_node -> Option<String> = s.inner.earnings_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.recognized_interest_node")]
    recognized_interest_node -> Option<String> = s.inner.recognized_interest_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.cash_fees_node")]
    cash_fees_node -> Option<String> = s.inner.cash_fees_node.clone();
});

#[pymethods]
impl PyCreditContextSpec {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.reference_values")]
    fn reference_values<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.reference_values)
    }
}
crate::bindings::macros::wire_methods!(
    PyCreditContextSpec,
    native::CreditContextSpec,
    "CreditContextSpec",
    module = "finstack_quant.statements_analytics._credit_context"
);

#[pyclass(
    name = "CreditContextReport",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextReport")]
#[derive(Clone)]
pub(super) struct PyCreditContextReport {
    pub(super) inner: native::CreditContextReport,
}

crate::bindings::macros::serde_repr!(PyCreditContextReport, "CreditContextReport");
crate::bindings::macros::wire_methods!(
    PyCreditContextReport,
    native::CreditContextReport,
    "CreditContextReport",
    module = "finstack_quant.statements_analytics._credit_context"
);

#[pyclass(
    name = "CreditMeasureRow",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow")]
#[derive(Clone)]
pub(super) struct PyCreditMeasureRow {
    pub(super) inner: native::CreditMeasureRow,
}

crate::bindings::macros::serde_repr!(PyCreditMeasureRow, "CreditMeasureRow");
crate::bindings::macros::wire_methods!(
    PyCreditMeasureRow,
    native::CreditMeasureRow,
    "CreditMeasureRow",
    module = "finstack_quant.statements_analytics._credit_context"
);

#[pymethods]
impl PyCreditContextSpec {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, borrowing_id, run_id, currency, periods, measures, reference_values, cfads_node=None, earnings_node=None, recognized_interest_node=None, cash_fees_node=None)"
    )]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextSpec.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "CreditContextSpec")?,
        })
    }
}

#[pymethods]
impl PyCreditContextReport {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextReport.borrowing_id")]
    fn borrowing_id(&self) -> &str {
        &self.inner.borrowing_id
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextReport.rows")]
    fn rows(&self) -> Vec<PyCreditMeasureRow> {
        self.inner
            .rows
            .iter()
            .cloned()
            .map(|inner| PyCreditMeasureRow { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextReport.coverage_to_table")]
    fn coverage_to_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .coverage_to_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyCreditContextReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCreditContextReport,
    "CreditContextReport",
    module = "finstack_quant.statements_analytics._credit_context"
);

#[pymethods]
impl PyCreditMeasureRow {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.period")]
    fn period(&self) -> String {
        self.inner.period.to_string()
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.measure")]
    fn measure<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.measure)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.date")]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.date)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.ratio")]
    fn ratio(&self) -> Option<f64> {
        match self.inner.value {
            native::CreditMeasureValue::Measured { ratio, .. } => Some(ratio),
            _ => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.numerator")]
    fn numerator(&self) -> Option<PyMoney> {
        match self.inner.value {
            native::CreditMeasureValue::Measured { numerator, .. } => {
                Some(PyMoney::from_inner(numerator))
            }
            _ => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.denominator")]
    fn denominator(&self) -> Option<PyMoney> {
        match self.inner.value {
            native::CreditMeasureValue::Measured { denominator, .. } => {
                Some(PyMoney::from_inner(denominator))
            }
            _ => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.reason")]
    fn reason(&self) -> Option<&str> {
        match &self.inner.value {
            native::CreditMeasureValue::Unavailable { reason } => Some(reason),
            _ => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditMeasureRow.reference_source_id")]
    fn reference_source_id(&self) -> Option<&str> {
        self.inner.reference_source_id.as_deref()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "evaluate_credit_context")]
#[pyfunction]
fn evaluate_credit_context(
    py: Python<'_>,
    results: PyRef<'_, PyStatementResult>,
    spec: &PyCreditContextSpec,
) -> PyResult<PyCreditContextReport> {
    let input = &results.inner;
    let spec = &spec.inner;
    let inner = py
        .detach(move || native::evaluate_credit_context(input, spec))
        .map_err(statements_to_py)?;
    Ok(PyCreditContextReport { inner })
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyCreditContextSpec>()?;
    module.add_class::<PyCreditContextReport>()?;
    module.add_class::<PyCreditMeasureRow>()?;
    module.add_function(wrap_pyfunction!(evaluate_credit_context, module)?)
}
