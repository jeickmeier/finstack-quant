use pyo3::prelude::*;

use finstack_quant_factor::{RiskMeasure, risk as model_risk};

use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};

use super::super::config::PyFactorCovarianceMatrix;
use super::super::sensitivity::PySensitivityMatrix;
use super::contributions::{PyPositionRiskDecomposition, PyRiskDecomposition};
use crate::bindings::dataframe_utils::{extract_2d_f64, extract_numeric_rows};
use crate::bindings::json_bridge::extract_typed_or_serde;

/// Storage order of an extracted position-by-scenario P&L matrix.
enum PositionPnlOrder {
    /// Already transposed into the scenario-major engine layout.
    ScenarioMajor,
    /// Position-major row order copied directly from a NumPy array.
    PositionMajor,
}

/// Owned position P&L matrix ready to cross a GIL-release boundary.
pub(super) struct PositionPnlMatrix {
    data: Vec<f64>,
    n_scenarios: usize,
    order: PositionPnlOrder,
}

impl PositionPnlMatrix {
    /// Wrap a buffer already in the scenario-major engine layout
    /// (`n_scenarios` rows of `n_positions` P&Ls, row-major).
    fn from_scenario_major(data: Vec<f64>, n_scenarios: usize) -> Self {
        Self {
            data,
            n_scenarios,
            order: PositionPnlOrder::ScenarioMajor,
        }
    }

    /// Number of scenarios represented by each position row.
    pub(super) fn n_scenarios(&self) -> usize {
        self.n_scenarios
    }

    /// Convert into the scenario-major layout expected by the Rust engine.
    ///
    /// NumPy inputs defer this O(`n_positions * n_scenarios`) transpose until
    /// after the caller releases the GIL.
    pub(super) fn into_scenario_major(self, n_positions: usize) -> Vec<f64> {
        match self.order {
            PositionPnlOrder::ScenarioMajor => self.data,
            PositionPnlOrder::PositionMajor if n_positions <= 1 || self.n_scenarios <= 1 => {
                self.data
            }
            PositionPnlOrder::PositionMajor => {
                transpose_row_major(&self.data, n_positions, self.n_scenarios)
            }
        }
    }
}

/// Transpose a flat row-major `rows × cols` buffer into `cols × rows`.
fn transpose_row_major(data: &[f64], rows: usize, cols: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(data.len());
    for c in 0..cols {
        for r in 0..rows {
            out.push(data[r * cols + c]);
        }
    }
    out
}

/// Extract position-major P&Ls from lists or a two-dimensional NumPy array.
fn extract_position_pnls(
    py: Python<'_>,
    position_pnls: &Bound<'_, PyAny>,
    n_positions: usize,
) -> PyResult<PositionPnlMatrix> {
    if let Some((data, rows, cols)) = extract_2d_f64(position_pnls, "position_pnls")? {
        if rows != n_positions {
            return Err(value_error(format!(
                "position_pnls must have {n_positions} rows, got {rows}"
            )));
        }
        return Ok(PositionPnlMatrix {
            data,
            n_scenarios: if n_positions == 0 { 0 } else { cols },
            order: PositionPnlOrder::PositionMajor,
        });
    }

    let nested = extract_numeric_rows(position_pnls, "position_pnls")?;
    let (data, n_scenarios) = py
        .detach(move || model_risk::flatten_position_pnls(&nested, n_positions))
        .map_err(core_to_py)?;
    Ok(PositionPnlMatrix {
        data,
        n_scenarios,
        order: PositionPnlOrder::ScenarioMajor,
    })
}

#[doc = pydoc!("finstack_quant.models.factor.risk._functions", "RiskMeasure")]
#[pyclass(
    name = "RiskMeasure",
    module = "finstack_quant.models.factor.risk",
    frozen
)]
#[derive(Clone, Copy)]
pub(in crate::bindings::models::factor) struct PyRiskMeasure {
    inner: RiskMeasure,
}

impl PyRiskMeasure {
    pub(in crate::bindings::models::factor) fn from_inner(inner: RiskMeasure) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRiskMeasure {
    #[doc = pydoc!("finstack_quant.models.factor.risk._functions", "RiskMeasure.variance")]
    #[staticmethod]
    fn variance() -> Self {
        Self {
            inner: RiskMeasure::Variance,
        }
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._functions", "RiskMeasure.volatility")]
    #[staticmethod]
    fn volatility() -> Self {
        Self {
            inner: RiskMeasure::Volatility,
        }
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._functions", "RiskMeasure.var")]
    #[staticmethod]
    fn var(confidence: f64) -> PyResult<Self> {
        RiskMeasure::var(confidence)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._functions", "RiskMeasure.expected_shortfall")]
    #[staticmethod]
    fn expected_shortfall(confidence: f64) -> PyResult<Self> {
        RiskMeasure::expected_shortfall(confidence)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

crate::bindings::macros::py_getters!(PyRiskMeasure("RiskMeasure", module = "finstack_quant.models.factor.risk._functions") |s| {
    kind -> PyResult<String> = crate::bindings::extract::tag(&s.inner);
    confidence -> Option<f64> = match s.inner {
        RiskMeasure::VaR { confidence } | RiskMeasure::ExpectedShortfall { confidence } => {
            Some(confidence)
        }
        _ => None,
    };
});

crate::bindings::macros::serde_repr!(PyRiskMeasure, "RiskMeasure", enum_fields);

crate::bindings::macros::wire_methods!(
    PyRiskMeasure,
    RiskMeasure,
    "RiskMeasure",
    module = "finstack_quant.models.factor.risk._functions"
);

pub(in crate::bindings::models::factor) fn extract_risk_measure(
    value: &Bound<'_, PyAny>,
) -> PyResult<RiskMeasure> {
    extract_typed_or_serde(value, "risk_measure", |measure: &PyRiskMeasure| {
        measure.inner
    })
}

/// Resolve `position_ids` and the position × scenario P&L matrix.
///
/// Accepted shapes for `position_pnls`:
///
/// - `pandas.DataFrame`, `polars.DataFrame`, or Arrow table — rows are scenarios,
///   columns are positions. `position_ids` defaults to the column labels; when
///   both are given they must agree in order, because values are read by position;
/// - nested list or 2-D NumPy array shaped `n_positions × n_scenarios`
///   (position-major), the Rust `flatten_position_pnls` layout WASM shares.
pub(super) fn extract_pnl_input(
    py: Python<'_>,
    position_ids: Option<Vec<String>>,
    position_pnls: &Bound<'_, PyAny>,
) -> PyResult<(Vec<String>, PositionPnlMatrix)> {
    use crate::bindings::dataframe_utils::{
        extract_2d_f64, is_dataframe_like, materialize_arrow_input, table_column_names,
    };
    use crate::bindings::matrix_input::check_axis_labels;
    if is_dataframe_like(position_pnls)? {
        let position_pnls = &materialize_arrow_input(position_pnls)?;
        let columns = table_column_names(position_pnls)?;
        let ids = position_ids.unwrap_or_else(|| columns.clone());
        let (data, n_scenarios, ncols) = extract_2d_f64(position_pnls, "position_pnls")?
            .ok_or_else(|| value_error("position_pnls DataFrame must be convertible to float64"))?;
        if ncols != ids.len() {
            return Err(value_error(format!(
                "position_pnls DataFrame has {} columns but {} position ids; \
                 rows are scenarios and columns are positions",
                ncols,
                ids.len()
            )));
        }
        check_axis_labels(
            columns,
            &ids,
            "position_pnls columns",
            "frame[position_ids]",
        )?;
        let matrix = PositionPnlMatrix::from_scenario_major(data, n_scenarios);
        return Ok((ids, matrix));
    }
    let ids = position_ids.ok_or_else(|| {
        value_error("position_ids is required unless position_pnls is a DataFrame")
    })?;
    let matrix = extract_position_pnls(py, position_pnls, ids.len())?;
    Ok((ids, matrix))
}

#[doc = pydoc!("finstack_quant.models.factor.risk._functions", "position_component_var")]
#[pyfunction]
#[pyo3(signature = (decomp, position_id))]
pub(super) fn position_component_var(
    decomp: &PyPositionRiskDecomposition,
    position_id: &str,
) -> PyResult<f64> {
    decomp.inner.component_var(position_id).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.factor.risk._functions", "decompose_factors")]
#[pyfunction]
#[pyo3(signature = (sensitivities, covariance, risk_measure, basis))]
pub(super) fn decompose_factors(
    py: Python<'_>,
    sensitivities: &PySensitivityMatrix,
    covariance: &Bound<'_, PyAny>,
    risk_measure: &Bound<'_, PyAny>,
    basis: &Bound<'_, PyAny>,
) -> PyResult<PyRiskDecomposition> {
    let covariance = extract_typed_or_serde(
        covariance,
        "covariance",
        |matrix: &PyFactorCovarianceMatrix| matrix.inner.clone(),
    )?;
    let measure = extract_risk_measure(risk_measure)?;
    let basis: finstack_quant_factor::FactorBasis =
        crate::bindings::json_bridge::py_to_serde(py, basis, "basis")?;

    let matrix = sensitivities.inner.clone();
    py.detach(move || {
        let result = model_risk::decompose_factors(&matrix, &covariance, &measure, &basis)
            .map_err(core_to_py)?;
        Ok(PyRiskDecomposition::from_inner(result))
    })
}
