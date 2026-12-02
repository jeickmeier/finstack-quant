//! Python bindings for `finstack_quant_factor::SensitivityMatrix`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::errors::{core_to_py, serde_json_to_py};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.factor._sensitivity", "SensitivityMatrix")]
#[pyclass(
    name = "SensitivityMatrix",
    module = "finstack_quant.models.factor",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PySensitivityMatrix {
    base_currency: finstack_quant_core::currency::Currency,
    pub(crate) inner: finstack_quant_factor::SensitivityMatrix,
}

impl PySensitivityMatrix {
    pub(crate) fn from_inner(
        inner: finstack_quant_factor::SensitivityMatrix,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Self {
        Self {
            inner,
            base_currency,
        }
    }
}

py_getters!(PySensitivityMatrix("SensitivityMatrix", module = "finstack_quant.models.factor._sensitivity") |s| {
    base_currency -> String = s.base_currency.to_string();
    position_ids -> Vec<String> = s.inner.position_ids().to_vec();
    factor_ids -> Vec<String> = s
        .inner
        .factor_ids()
        .iter()
        .map(ToString::to_string)
        .collect();
    n_positions -> usize = s.inner.n_positions();
    n_factors -> usize = s.inner.n_factors();
});

#[pymethods]
impl PySensitivityMatrix {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.factor._sensitivity", "SensitivityMatrix.delta")]
    #[pyo3(text_signature = "($self, position_idx, factor_idx)")]
    fn delta(
        &self,
        position_idx: &Bound<'_, PyAny>,
        factor_idx: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let position_idx = if let Ok(id) = position_idx.extract::<String>() {
            self.inner
                .position_index(&id)
                .ok_or_else(|| crate::errors::key_error(id))?
        } else {
            if crate::bindings::dataframe_utils::is_bool_scalar(position_idx) {
                return Err(crate::errors::type_error(
                    "position_idx must be an int or str, not bool",
                ));
            }
            position_idx.extract::<usize>()?
        };
        let factor_idx = if let Ok(id) = factor_idx.extract::<String>() {
            self.inner
                .factor_index(&id)
                .ok_or_else(|| crate::errors::key_error(id))?
        } else {
            if crate::bindings::dataframe_utils::is_bool_scalar(factor_idx) {
                return Err(crate::errors::type_error(
                    "factor_idx must be an int or str, not bool",
                ));
            }
            factor_idx.extract::<usize>()?
        };
        self.inner
            .delta(position_idx, factor_idx)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.factor._sensitivity", "SensitivityMatrix.position_deltas")]
    #[pyo3(text_signature = "($self, position_idx)")]
    fn position_deltas(&self, position_idx: usize) -> PyResult<Vec<f64>> {
        self.inner
            .position_deltas(position_idx)
            .map(<[f64]>::to_vec)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.factor._sensitivity", "SensitivityMatrix.factor_deltas")]
    #[pyo3(text_signature = "($self, factor_idx)")]
    fn factor_deltas(&self, factor_idx: usize) -> PyResult<Vec<f64>> {
        self.inner.factor_deltas(factor_idx).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "SensitivityMatrix(positions={}, factors={})",
            self.inner.n_positions(),
            self.inner.n_factors()
        )
    }
}

impl PySensitivityMatrix {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }

    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            serde_json::to_string(
                &finstack_quant_portfolio::sensitivity::SensitivityMatrixJson::from_matrix(
                    &self.inner,
                    self.base_currency,
                ),
            )
        })
        .map_err(|err| serde_json_to_py(err, "failed to serialize SensitivityMatrix"))
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        enum DecodeError {
            Json(serde_json::Error),
            Core(finstack_quant_core::Error),
        }

        py.detach(|| {
            let wire: finstack_quant_portfolio::sensitivity::SensitivityMatrixJson =
                serde_json::from_str(json).map_err(DecodeError::Json)?;
            let base_currency = wire.base_currency;
            let inner = finstack_quant_factor::SensitivityMatrix::try_from(wire)
                .map_err(DecodeError::Core)?;
            Ok(Self::from_inner(inner, base_currency))
        })
        .map_err(|err| match err {
            DecodeError::Json(e) => serde_json_to_py(e, "invalid SensitivityMatrix JSON"),
            DecodeError::Core(e) => core_to_py(e),
        })
    }
}

tabular_methods!(
    PySensitivityMatrix,
    "SensitivityMatrix",
    module = "finstack_quant.models.factor._sensitivity",
    index = "position_id"
);

wire_methods!(
    PySensitivityMatrix,
    "SensitivityMatrix",
    module = "finstack_quant.models.factor._sensitivity",
    encode = encode_json,
    decode = decode_json
);
