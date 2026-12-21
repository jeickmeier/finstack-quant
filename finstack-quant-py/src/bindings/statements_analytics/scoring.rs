//! Typed admission of statement observations to native credit scoring models.

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::py_to_date;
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
) -> PyResult<Vec<PyScoringResult>> {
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
    Ok(py
        .detach(|| analysis::score_statement_series(results, &requested))
        .map_err(statements_to_py)?
        .into_iter()
        .map(PyScoringResult::from_inner)
        .collect())
}

#[pyfunction]
#[doc = pydoc!("finstack_quant.statements_analytics._scoring", "score_series_table")]
fn score_series_table(
    periods: Vec<String>,
    scores: Vec<PyRef<'_, PyScoringResult>>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let periods = periods
        .iter()
        .map(|period| crate::bindings::statements::parse_period_id(period))
        .collect::<PyResult<Vec<_>>>()?;
    let scores: Vec<_> = scores.iter().map(|score| score.inner.clone()).collect();
    let table =
        analysis::score_series_table(&periods, &scores).map_err(crate::errors::core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyCreditScoringModel>()?;
    module.add_function(wrap_pyfunction!(score_statement, module)?)?;
    module.add_function(wrap_pyfunction!(score_statement_series, module)?)?;
    module.add_function(wrap_pyfunction!(score_series_table, module)?)?;
    Ok(())
}
