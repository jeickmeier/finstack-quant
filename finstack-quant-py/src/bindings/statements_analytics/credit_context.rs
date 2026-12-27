//! Dated credit context inputs, result evidence and tabular presentation.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::fields_from_py;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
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

serde_repr!(PyCreditContextSpec, "CreditContextSpec");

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

py_getters!(PyCreditContextSpec("CreditContextSpec", module = "finstack_quant.statements_analytics._credit_context") |s| {
    borrowing_id -> String = s.inner.borrowing_id.clone();
    run_id -> String = s.inner.run_id.clone();
    currency -> String = s.inner.currency.to_string();
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
    measures -> PyResult<Vec<String>> = s.inner.measures.iter().map(crate::bindings::extract::label).collect();
    cfads_node -> Option<String> = s.inner.cfads_node.clone();
    earnings_node -> Option<String> = s.inner.earnings_node.clone();
    recognized_interest_node -> Option<String> = s.inner.recognized_interest_node.clone();
    cash_fees_node -> Option<String> = s.inner.cash_fees_node.clone();
});

serde_getters!(
    PyCreditContextSpec(
        "CreditContextSpec",
        module = "finstack_quant.statements_analytics._credit_context"
    ) | s
        | {
            reference_values = &s.inner.reference_values;
        }
);

wire_methods!(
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

serde_repr!(PyCreditContextReport, "CreditContextReport");
plot_accessor!(
    PyCreditContextReport,
    "CreditContextReport",
    module = "finstack_quant.statements_analytics._credit_context"
);

wire_methods!(
    PyCreditContextReport,
    native::CreditContextReport,
    "CreditContextReport",
    module = "finstack_quant.statements_analytics._credit_context"
);

#[pymethods]
impl PyCreditContextReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._credit_context", "CreditContextReport.coverage_to_table")]
    fn coverage_to_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .coverage_to_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyCreditContextReport("CreditContextReport", module = "finstack_quant.statements_analytics._credit_context") |s| {
    borrowing_id -> &str = &s.inner.borrowing_id;
    currency -> String = s.inner.currency.to_string();
    rows -> Vec<PyCreditMeasureRow> = s
        .inner
        .rows
        .iter()
        .cloned()
        .map(|inner| PyCreditMeasureRow { inner })
        .collect();
});

serde_getters!(
    PyCreditContextReport(
        "CreditContextReport",
        module = "finstack_quant.statements_analytics._credit_context"
    ) | s
        | {
            run = &s.inner.run;
            coverage = &s.inner.coverage;
        }
);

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

serde_repr!(PyCreditMeasureRow, "CreditMeasureRow");
wire_methods!(
    PyCreditMeasureRow,
    native::CreditMeasureRow,
    "CreditMeasureRow",
    module = "finstack_quant.statements_analytics._credit_context"
);

py_getters!(PyCreditMeasureRow("CreditMeasureRow", module = "finstack_quant.statements_analytics._credit_context") |s| {
    period -> String = s.inner.period.to_string();
    ratio -> Option<f64> = match s.inner.value {
        native::CreditMeasureValue::Measured { ratio, .. } => Some(ratio),
        _ => None,
    };
    numerator -> Option<PyMoney> = match s.inner.value {
        native::CreditMeasureValue::Measured { numerator, .. } => {
            Some(PyMoney::from_inner(numerator))
        }
        _ => None,
    };
    denominator -> Option<PyMoney> = match s.inner.value {
        native::CreditMeasureValue::Measured { denominator, .. } => {
            Some(PyMoney::from_inner(denominator))
        }
        _ => None,
    };
    reason -> Option<&str> = match &s.inner.value {
        native::CreditMeasureValue::Unavailable { reason } => Some(reason),
        _ => None,
    };
    reference_source_id -> Option<&str> = s.inner.reference_source_id.as_deref();
});

serde_getters!(
    PyCreditMeasureRow(
        "CreditMeasureRow",
        module = "finstack_quant.statements_analytics._credit_context"
    ) | s
        | {
            measure = &s.inner.measure;
        }
);

py_py_getters!(PyCreditMeasureRow("CreditMeasureRow", module = "finstack_quant.statements_analytics._credit_context") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.date);
});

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
