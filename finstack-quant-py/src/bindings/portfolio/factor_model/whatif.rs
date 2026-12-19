//! Python bindings for factor-model what-if and factor-stress results
//! (Rust `factor_model::whatif`): `WhatIfResult`, `FactorContributionDelta`,
//! `StressResult` and `StressPnl`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::models::factor::risk::PyRiskDecomposition;
use crate::errors::core_to_py;
use finstack_quant_portfolio::factor_model as fm;
use finstack_quant_portfolio::factor_model::FactorContributionDelta;
use finstack_quant_portfolio::factor_model::StressPnl;
use finstack_quant_portfolio::factor_model::StressResult;
use finstack_quant_portfolio::factor_model::WhatIfResult;
use pyo3::prelude::*;

/// Deserialize what-if position changes straight into the canonical Rust
/// `PositionChange` wire shape (`{"kind": "remove" | "resize", ...}`).
pub(super) fn parse_position_changes(
    py: Python<'_>,
    changes: &Bound<'_, PyAny>,
) -> PyResult<Vec<fm::PositionChange>> {
    py_to_serde(py, changes, "position changes")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "FactorContributionDelta")]
#[pyclass(
    name = "FactorContributionDelta",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyFactorContributionDelta {
    pub(crate) inner: FactorContributionDelta,
}

impl PyFactorContributionDelta {
    fn from_inner(inner: FactorContributionDelta) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyFactorContributionDelta,
    FactorContributionDelta,
    "FactorContributionDelta",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
py_getters!(PyFactorContributionDelta("FactorContributionDelta", module = "finstack_quant.portfolio._factor_model.whatif") |s| {
    factor_id -> String = s.inner.factor_id.as_str().to_owned();
    absolute_change -> f64 = s.inner.absolute_change;
    relative_change -> Option<f64> = s.inner.relative_change;
});
serde_repr!(PyFactorContributionDelta, "FactorContributionDelta");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "WhatIfResult")]
#[pyclass(
    name = "WhatIfResult",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyWhatIfResult {
    pub(crate) inner: WhatIfResult,
}

impl PyWhatIfResult {
    pub(super) fn from_inner(inner: WhatIfResult) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyWhatIfResult,
    WhatIfResult,
    "WhatIfResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
py_getters!(PyWhatIfResult("WhatIfResult", module = "finstack_quant.portfolio._factor_model.whatif") |s| {
    before -> PyRiskDecomposition = PyRiskDecomposition::from_inner(s.inner.before.clone());
    after -> PyRiskDecomposition = PyRiskDecomposition::from_inner(s.inner.after.clone());
    delta -> Vec<PyFactorContributionDelta> = s
        .inner
        .delta
        .iter()
        .cloned()
        .map(PyFactorContributionDelta::from_inner)
        .collect();
});
serde_repr!(PyWhatIfResult, "WhatIfResult");

impl PyWhatIfResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyWhatIfResult,
    "WhatIfResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

fn stress_pnl_rows(result: &StressPnl) -> impl Iterator<Item = (String, f64)> + '_ {
    result
        .position_pnl
        .iter()
        .map(|(id, pnl)| (id.as_str().to_owned(), *pnl))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressResult")]
#[pyclass(
    name = "StressResult",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressResult {
    pub(crate) inner: StressResult,
}

impl PyStressResult {
    pub(super) fn from_inner(inner: StressResult) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyStressResult,
    StressResult,
    "StressResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
py_getters!(PyStressResult("StressResult", module = "finstack_quant.portfolio._factor_model.whatif") |s| {
    total_pnl -> f64 = s.inner.pnl.total_pnl;
    position_pnl -> Vec<(String, f64)> = stress_pnl_rows(&s.inner.pnl).collect();
    stressed_decomposition -> PyRiskDecomposition =
        PyRiskDecomposition::from_inner(s.inner.stressed_decomposition.clone());
});
serde_repr!(PyStressResult, "StressResult");

impl PyStressResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.pnl.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyStressResult,
    "StressResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressPnl")]
#[pyclass(
    name = "StressPnl",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressPnl {
    pub(crate) inner: StressPnl,
}

impl PyStressPnl {
    pub(super) fn from_inner(inner: StressPnl) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyStressPnl,
    StressPnl,
    "StressPnl",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
py_getters!(PyStressPnl("StressPnl", module = "finstack_quant.portfolio._factor_model.whatif") |s| {
    total_pnl -> f64 = s.inner.total_pnl;
    position_pnl -> Vec<(String, f64)> = stress_pnl_rows(&s.inner).collect();
});
serde_repr!(PyStressPnl, "StressPnl");

impl PyStressPnl {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyStressPnl,
    "StressPnl",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
