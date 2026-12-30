//! Typed admission of statement observations to native credit scoring models.

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::models::credit::PyScoringResult;
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::errors::statements_to_py;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements_analytics::analysis::{self, CreditScoringModel};
use pyo3::prelude::*;

#[pyclass(
    name = "CreditScoringModel",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel")]
#[derive(Clone)]
pub(super) struct PyCreditScoringModel {
    inner: CreditScoringModel,
}

crate::bindings::macros::serde_repr!(PyCreditScoringModel, "CreditScoringModel");
crate::bindings::macros::wire_methods!(
    PyCreditScoringModel,
    CreditScoringModel,
    "CreditScoringModel",
    module = "finstack_quant.statements_analytics._scoring"
);

#[pymethods]
impl PyCreditScoringModel {
    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.altman_z")]
    fn altman_z(market_equity: &PyMoney, as_of: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: CreditScoringModel::AltmanZ {
                market_equity: market_equity.inner,
                as_of: py_to_date(as_of)?,
            },
        })
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.altman_z_prime")]
    fn altman_z_prime() -> Self {
        Self {
            inner: CreditScoringModel::AltmanZPrime,
        }
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.altman_z_double_prime")]
    fn altman_z_double_prime() -> Self {
        Self {
            inner: CreditScoringModel::AltmanZDoublePrime,
        }
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.altman_em")]
    fn altman_em() -> Self {
        Self {
            inner: CreditScoringModel::AltmanEm,
        }
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.ohlson_o")]
    #[pyo3(signature = (price_level_index), text_signature = "(price_level_index)")]
    fn ohlson_o(price_level_index: f64) -> Self {
        Self {
            inner: CreditScoringModel::OhlsonO { price_level_index },
        }
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "CreditScoringModel.zmijewski")]
    fn zmijewski() -> Self {
        Self {
            inner: CreditScoringModel::Zmijewski,
        }
    }
}

#[pyfunction]
#[doc = pydoc!("finstack_quant.statements_analytics._scoring", "score_statement")]
fn score_statement(
    py: Python<'_>,
    results: PyRef<'_, PyStatementResult>,
    period: &str,
    model: &PyCreditScoringModel,
) -> PyResult<PyScoringResult> {
    let period: PeriodId = crate::bindings::statements::parse_period_id(period)?;
    let results = &results.inner;
    let score = py
        .detach(|| analysis::score_statement(results, &period, &model.inner))
        .map_err(statements_to_py)?;
    Ok(PyScoringResult::from_inner(score))
}

#[pyfunction]
#[doc = pydoc!("finstack_quant.statements_analytics._scoring", "score_statement_series")]
fn score_statement_series(
    py: Python<'_>,
    results: PyRef<'_, PyStatementResult>,
    rows: Vec<(String, PyCreditScoringModel)>,
) -> PyResult<PyScoreSeries> {
    let results = &results.inner;
    let requested = rows
        .into_iter()
        .map(|(period, model)| {
            Ok((
                crate::bindings::statements::parse_period_id(&period)?,
                model.inner,
            ))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let inner = py
        .detach(|| analysis::score_statement_series(results, &requested))
        .map_err(statements_to_py)?;
    Ok(PyScoreSeries { inner })
}

#[doc = pydoc!("finstack_quant.statements_analytics._scoring", "ScoreSeries")]
#[pyclass(
    name = "ScoreSeries",
    module = "finstack_quant.statements_analytics",
    frozen
)]
struct PyScoreSeries {
    inner: analysis::ScoreSeries,
}

#[pymethods]
impl PyScoreSeries {
    #[new]
    #[doc = pydoc!("finstack_quant.statements_analytics._scoring", "ScoreSeries.__init__")]
    fn new(periods: Vec<String>, scores: Vec<PyRef<'_, PyScoringResult>>) -> PyResult<Self> {
        let periods = periods
            .iter()
            .map(|period| crate::bindings::statements::parse_period_id(period))
            .collect::<PyResult<Vec<_>>>()?;
        let scores = scores.iter().map(|score| score.inner.clone()).collect();
        let inner = analysis::ScoreSeries::new(periods, scores).map_err(statements_to_py)?;
        Ok(Self { inner })
    }
}

serde_repr!(PyScoreSeries, "ScoreSeries");
wire_methods!(
    PyScoreSeries,
    analysis::ScoreSeries,
    "ScoreSeries",
    module = "finstack_quant.statements_analytics._scoring",
    validate_with = crate::errors::statements_to_py
);

py_getters!(PyScoreSeries("ScoreSeries", module = "finstack_quant.statements_analytics._scoring") |s| {
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
    scores -> Vec<PyScoringResult> = s.inner.scores.iter().cloned().map(PyScoringResult::from_inner).collect();
});
plot_accessor!(
    PyScoreSeries,
    "ScoreSeries",
    module = "finstack_quant.statements_analytics._scoring"
);
tabular_methods!(
    PyScoreSeries,
    "ScoreSeries",
    module = "finstack_quant.statements_analytics._scoring",
    table = to_table
);

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyCreditScoringModel>()?;
    module.add_function(wrap_pyfunction!(score_statement, module)?)?;
    module.add_function(wrap_pyfunction!(score_statement_series, module)?)?;
    module.add_class::<PyScoreSeries>()?;
    Ok(())
}
