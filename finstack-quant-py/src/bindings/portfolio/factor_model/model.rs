//! Stateful `FactorModel` handle over `finstack_quant_portfolio::factor_model::FactorModel`.
//!
//! The handle is built once from a `FactorModelConfig` and then reused for
//! assignment, sensitivities, risk decomposition, position what-if and factor
//! stress. Every method converts its arguments and calls one Rust method.

use pyo3::prelude::*;

use finstack_quant_factor::{FactorId, FactorModelConfig};
use finstack_quant_portfolio::factor_model::FactorModel;

use crate::bindings::models::factor::config::PyFactorModelConfig;
use crate::bindings::models::factor::sensitivity::PySensitivityMatrix;
use crate::errors::portfolio_to_py;

use super::assignment::PyFactorAssignmentReport;
use super::whatif::{PyStressPnl, PyStressResult, PyWhatIfResult, parse_position_changes};
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::models::factor::risk::PyRiskDecomposition;
use crate::bindings::portfolio::container::PyPortfolio;

/// Convert ``dict``, ``pandas.Series``, 2-column DataFrame/Arrow table, or
/// ``(factor_id, shift)`` pairs into Rust factor stresses.
fn to_stresses(stresses: &Bound<'_, PyAny>) -> PyResult<Vec<(FactorId, f64)>> {
    use crate::bindings::dataframe_utils::{
        extract_indexed_table_rows, extract_numeric_table_column, extract_real_f64,
        is_dataframe_like, is_missing_cell, is_pandas_series, materialize_arrow_input,
        table_column_names, table_column_to_pylist,
    };
    // Match the table readers' missing-cell representation for Rust validation.
    let extract_shift =
        |value: &Bound<'_, PyAny>| match extract_real_f64(value, "factor stress shift") {
            Err(_) if is_missing_cell(value)? => Ok(f64::NAN),
            result => result,
        };
    if let Ok(dict) = stresses.cast::<pyo3::types::PyDict>() {
        return dict
            .iter()
            .map(|(id, shift)| {
                Ok((
                    FactorId::new(id.extract::<String>()?),
                    extract_shift(&shift)?,
                ))
            })
            .collect();
    }
    if is_pandas_series(stresses)? {
        return extract_indexed_table_rows(stresses, "stresses", |id| {
            id.extract::<String>().map(FactorId::new)
        });
    }
    if is_dataframe_like(stresses)? {
        let stresses = &materialize_arrow_input(stresses)?;
        let cols = table_column_names(stresses)?;
        if cols.len() != 2 {
            return Err(crate::errors::value_error(format!(
                "stresses DataFrame must have 2 columns (factor_id, shift), got {}",
                cols.len()
            )));
        }
        let ids: Vec<String> = table_column_to_pylist(stresses, &cols[0])?
            .unwrap_or_default()
            .into_iter()
            .map(|obj| obj.extract::<String>())
            .collect::<PyResult<_>>()?;
        let vals = extract_numeric_table_column(stresses, &cols[1])?;
        return Ok(ids
            .into_iter()
            .zip(vals)
            .map(|(factor_id, shift)| (FactorId::new(factor_id), shift))
            .collect());
    }
    let pairs: Vec<(String, Bound<'_, PyAny>)> = stresses.extract()?;
    pairs
        .into_iter()
        .map(|(factor_id, shift)| Ok((FactorId::new(factor_id), extract_shift(&shift)?)))
        .collect()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel")]
#[pyclass(name = "FactorModel", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyFactorModel {
    pub(crate) inner: FactorModel,
}

#[pymethods]
impl PyFactorModel {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.from_config")]
    #[staticmethod]
    #[pyo3(text_signature = "(config)")]
    fn from_config(py: Python<'_>, config: PyRef<'_, PyFactorModelConfig>) -> PyResult<Self> {
        let config: FactorModelConfig = config.inner.clone();
        let inner = py
            .detach(move || FactorModel::from_config(config))
            .map_err(portfolio_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.assign_factors")]
    #[pyo3(text_signature = "($self, portfolio, market)")]
    fn assign_factors(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
    ) -> PyResult<PyFactorAssignmentReport> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let inner = &self.inner;
        py.detach(move || inner.assign_factors(portfolio, market))
            .map(PyFactorAssignmentReport::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.compute_sensitivities")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of)")]
    fn compute_sensitivities(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PySensitivityMatrix> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let inner = &self.inner;
        py.detach(move || inner.compute_sensitivities(portfolio, market, as_of))
            .map(PySensitivityMatrix::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.analyze")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of)")]
    fn analyze(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyRiskDecomposition> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let inner = &self.inner;
        py.detach(move || inner.analyze(portfolio, market, as_of))
            .map(PyRiskDecomposition::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.analyze_systematic")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of)")]
    fn analyze_systematic(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyRiskDecomposition> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let inner = &self.inner;
        py.detach(move || inner.analyze_systematic(portfolio, market, as_of))
            .map(PyRiskDecomposition::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.position_what_if")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of, changes)")]
    fn position_what_if(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        changes: &Bound<'_, PyAny>,
    ) -> PyResult<PyWhatIfResult> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let changes = parse_position_changes(py, changes)?;
        let inner = &self.inner;
        py.detach(move || inner.position_what_if(portfolio, market, as_of, &changes))
            .map(PyWhatIfResult::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.factor_stress")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of, stresses)")]
    fn factor_stress(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        stresses: &Bound<'_, PyAny>,
    ) -> PyResult<PyStressResult> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let stresses = to_stresses(stresses)?;
        let inner = &self.inner;
        py.detach(move || inner.factor_stress(portfolio, market, as_of, &stresses))
            .map(PyStressResult::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.model", "FactorModel.factor_stress_pnl")]
    #[pyo3(text_signature = "($self, portfolio, market, as_of, stresses)")]
    fn factor_stress_pnl(
        &self,
        py: Python<'_>,
        portfolio: PyRef<'_, PyPortfolio>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        stresses: &Bound<'_, PyAny>,
    ) -> PyResult<PyStressPnl> {
        let portfolio = &portfolio.inner;
        let market = &market.inner;
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        let stresses = to_stresses(stresses)?;
        let inner = &self.inner;
        py.detach(move || inner.factor_stress_pnl(portfolio, market, as_of, &stresses))
            .map(PyStressPnl::from_inner)
            .map_err(portfolio_to_py)
    }

    fn __repr__(&self) -> String {
        format!("FactorModel(factors={})", self.inner.factors().len())
    }
}
